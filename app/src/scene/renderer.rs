use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use glow::{Context, HasContext, NativeBuffer, NativeFramebuffer, NativeProgram, NativeRenderbuffer, NativeTexture, NativeUniformLocation, NativeVertexArray};

use super::Scene;
use super::clouds::{CLOUD_STRIDE, LAYERS, Layer, SPAN, mesh};
use super::entities::{ENTITY_STRIDE, Kit};
use super::mat::{Mat, invert, look_at, multiply, perspective, to_f32};
use super::mesh::{Halo, STRIDE};
use super::mobs::{Buffers, Herd, has_mobs, herd_mesh};
use super::shaders::{BLOCK_FS, BLOCK_VS, CLOUD_FS, CLOUD_VS, ENTITY_FS, ENTITY_VS, HALO_FS, HALO_VS, PART_FS, PART_VS, SKY_FS, SKY_VS};
use super::textures::{SIZE, TexSet};

pub fn rgb(hex: &str) -> [f64; 3] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);

    [(n >> 16) as f64 / 255.0, ((n >> 8) & 255) as f64 / 255.0, (n & 255) as f64 / 255.0]
}

pub fn f3(v: [f64; 3]) -> [f32; 3] {
    v.map(|x| x as f32)
}

struct Program {
    prog: NativeProgram,
    uni: RefCell<HashMap<&'static str, Option<NativeUniformLocation>>>,
}

impl Program {
    fn loc(&self, gl: &Context, name: &'static str) -> Option<NativeUniformLocation> {
        let mut cache = self.uni.borrow_mut();

        *cache.entry(name).or_insert_with(|| unsafe { gl.get_uniform_location(self.prog, name) })
    }
}

fn source(gl: &Context, src: &str) -> String {
    if gl.version().is_embedded {
        return src.to_string();
    }

    src.replacen("#version 300 es", "#version 330 core", 1)
}

fn compile(gl: &Context, vs: &str, fs: &str) -> Result<Program, String> {
    unsafe {
        let prog = gl.create_program()?;
        for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
            let sh = gl.create_shader(kind)?;
            gl.shader_source(sh, &source(gl, src));
            gl.compile_shader(sh);
            if !gl.get_shader_compile_status(sh) {
                return Err(gl.get_shader_info_log(sh));
            }

            gl.attach_shader(prog, sh);
        }

        gl.link_program(prog);
        if !gl.get_program_link_status(prog) {
            return Err(gl.get_program_info_log(prog));
        }

        Ok(Program { prog, uni: RefCell::new(HashMap::new()) })
    }
}

struct Dynamic {
    vao: NativeVertexArray,
    buffer: NativeBuffer,
}

struct Vao {
    vao: NativeVertexArray,
    count: i32,
}

struct MeshVaos {
    solid: Vao,
    trans: Vao,
    halos: Vao,
}

pub struct Cam {
    eye: [f32; 3],
    vp: [f32; 16],
    inv: [f32; 16],
}

pub struct View {
    pub fov: f64,
    pub pitch: f64,
    pub dist: f64,
    pub shift: f64,
    pub look_y: f64,
    pub w: u32,
    pub h: u32,
    pub yaw: f64,
}

pub struct Target {
    msaa: NativeFramebuffer,
    color: NativeRenderbuffer,
    depth: NativeRenderbuffer,
    resolve: NativeFramebuffer,
    pub texture: NativeTexture,
    pub w: u32,
    pub h: u32,
    samples: i32,
}

pub struct Readback {
    pbos: [NativeBuffer; 2],
    len: usize,
    idx: usize,
    primed: bool,
}

impl Readback {
    pub fn new(gl: &Context) -> Result<Readback, String> {
        let pbos = unsafe { [gl.create_buffer()?, gl.create_buffer()?] };

        Ok(Readback { pbos, len: 0, idx: 0, primed: false })
    }

    fn fit(&mut self, gl: &Context, len: usize) {
        if self.len == len {
            return;
        }

        unsafe {
            for pbo in self.pbos {
                gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(pbo));
                gl.buffer_data_size(glow::PIXEL_PACK_BUFFER, len as i32, glow::STREAM_READ);
            }
        }

        self.len = len;
        self.primed = false;
    }

    pub fn read(&mut self, gl: &Context, target: &Target, sink: &mut dyn FnMut(&[u8])) -> bool {
        self.fit(gl, (target.w * target.h * 4) as usize);
        let prev = self.pbos[self.idx ^ 1];
        let ret = unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.resolve));
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(self.pbos[self.idx]));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(0, 0, target.w as i32, target.h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::BufferOffset(0));
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            let ret = self.primed && copy_out(gl, prev, self.len, sink);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            ret
        };

        self.idx ^= 1;
        self.primed = true;

        ret
    }
}

unsafe fn copy_out(gl: &Context, pbo: NativeBuffer, len: usize, sink: &mut dyn FnMut(&[u8])) -> bool {
    unsafe {
        gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(pbo));
        let ptr = gl.map_buffer_range(glow::PIXEL_PACK_BUFFER, 0, len as i32, glow::MAP_READ_BIT);
        if ptr.is_null() {
            return false;
        }

        sink(std::slice::from_raw_parts(ptr, len));
        gl.unmap_buffer(glow::PIXEL_PACK_BUFFER);

        true
    }
}

impl Target {
    pub fn new(gl: &Context, w: u32, h: u32) -> Result<Target, String> {
        unsafe {
            let samples = gl.get_parameter_i32(glow::MAX_SAMPLES).clamp(1, 4);
            let mut target = Target {
                msaa: gl.create_framebuffer()?,
                color: gl.create_renderbuffer()?,
                depth: gl.create_renderbuffer()?,
                resolve: gl.create_framebuffer()?,
                texture: gl.create_texture()?,
                w: 0,
                h: 0,
                samples,
            };

            target.resize(gl, w, h);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.msaa));
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(target.color));
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(target.depth));
            gl.bind_texture(glow::TEXTURE_2D, Some(target.texture));
            for (k, v) in [
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }

            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.resolve));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(target.texture), 0);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);

            Ok(target)
        }
    }

    pub fn resize(&mut self, gl: &Context, w: u32, h: u32) {
        let (w, h) = (w.max(1), h.max(1));
        if self.w == w && self.h == h {
            return;
        }

        self.w = w;
        self.h = h;
        unsafe {
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(self.color));
            gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, self.samples, glow::RGBA8, w as i32, h as i32);
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(self.depth));
            gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, self.samples, glow::DEPTH_COMPONENT24, w as i32, h as i32);
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);

            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w as i32, h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
        }
    }

    fn begin(&self, gl: &Context) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.msaa));
            gl.viewport(0, 0, self.w as i32, self.h as i32);
        }
    }

    fn finish(&self, gl: &Context) {
        let (w, h) = (self.w as i32, self.h as i32);
        unsafe {
            gl.color_mask(false, false, false, true);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.color_mask(true, true, true, true);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.msaa));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.resolve));
            gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }

    pub fn read(&self, gl: &Context) -> Vec<u8> {
        let px = self.read_raw(gl);
        let row = (self.w * 4) as usize;
        let mut flipped = Vec::with_capacity(px.len());
        for line in px.chunks_exact(row).rev() {
            flipped.extend_from_slice(line);
        }

        flipped
    }

    pub fn read_raw(&self, gl: &Context) -> Vec<u8> {
        let mut px = vec![0u8; (self.w * self.h * 4) as usize];
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.resolve));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(0, 0, self.w as i32, self.h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }

        px
    }
}

pub struct Renderer {
    gl: Arc<Context>,
    block: Program,
    sky: Program,
    part: Program,
    halo: Program,
    entity: Program,
    cloud: Program,
    bufs: Buffers,
    ent_solid: Dynamic,
    ent_trans: Dynamic,
    textures: HashMap<String, NativeTexture>,
    meshes: HashMap<String, MeshVaos>,
    particles: HashMap<i32, NativeVertexArray>,
    clouds: Vec<Vao>,
    sky_vao: NativeVertexArray,
    view_h: f64,
}

fn attribs(gl: &Context, list: &[(u32, i32, i32)], bytes: i32) {
    for (loc, size, offset) in list {
        unsafe {
            gl.enable_vertex_attrib_array(*loc);
            gl.vertex_attrib_pointer_f32(*loc, *size, glow::FLOAT, false, bytes, offset * 4);
        }
    }
}

fn floats(data: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}

fn upload(gl: &Context, data: &[f32], usage: u32) {
    unsafe {
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, floats(data), usage);
    }
}

fn dynamic_vao(gl: &Context) -> Result<Dynamic, String> {
    unsafe {
        let vao = gl.create_vertex_array()?;
        let buffer = gl.create_buffer()?;
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
        attribs(gl, &[(0, 3, 0), (1, 2, 3), (2, 3, 5), (3, 3, 8), (4, 2, 11)], (ENTITY_STRIDE * 4) as i32);
        gl.bind_vertex_array(None);

        Ok(Dynamic { vao, buffer })
    }
}

impl Renderer {
    pub fn new(gl: Arc<Context>) -> Result<Renderer, String> {
        let ent_solid = dynamic_vao(&gl)?;
        let ent_trans = dynamic_vao(&gl)?;
        let sky_vao = unsafe { gl.create_vertex_array()? };

        Ok(Renderer {
            block: compile(&gl, BLOCK_VS, BLOCK_FS)?,
            sky: compile(&gl, SKY_VS, SKY_FS)?,
            part: compile(&gl, PART_VS, PART_FS)?,
            halo: compile(&gl, HALO_VS, HALO_FS)?,
            entity: compile(&gl, ENTITY_VS, ENTITY_FS)?,
            cloud: compile(&gl, CLOUD_VS, CLOUD_FS)?,
            bufs: Buffers { solid: Vec::new(), trans: Vec::new() },
            ent_solid,
            ent_trans,
            textures: HashMap::new(),
            meshes: HashMap::new(),
            particles: HashMap::new(),
            clouds: Vec::new(),
            sky_vao,
            view_h: 1.0,
            gl,
        })
    }

    pub fn gl(&self) -> &Arc<Context> {
        &self.gl
    }

    fn texture_for(&mut self, set: &TexSet) -> Option<NativeTexture> {
        if let Some(t) = self.textures.get(&set.id) {
            return Some(*t);
        }

        let gl = &self.gl;
        let size = SIZE as i32;
        let tex = unsafe { gl.create_texture().ok()? };
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(tex));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_3d(
                glow::TEXTURE_2D_ARRAY,
                0,
                glow::RGBA8 as i32,
                size,
                size,
                set.layers.len() as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            for (i, layer) in set.layers.iter().enumerate() {
                gl.tex_sub_image_3d(
                    glow::TEXTURE_2D_ARRAY,
                    0,
                    0,
                    0,
                    i as i32,
                    size,
                    size,
                    1,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&layer.px)),
                );
            }

            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MAX_LEVEL, 2);
            gl.generate_mipmap(glow::TEXTURE_2D_ARRAY);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MIN_FILTER, glow::NEAREST_MIPMAP_NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
        }

        self.textures.insert(set.id.clone(), tex);

        Some(tex)
    }

    fn atlas_for(&mut self, kit: &Kit) -> Option<NativeTexture> {
        if let Some(t) = self.textures.get(&kit.id) {
            return Some(*t);
        }

        let gl = &self.gl;
        let img = &kit.atlas;
        let tex = unsafe { gl.create_texture().ok()? };
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                img.w as i32,
                img.h as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&img.px)),
            );
            for (k, v) in [
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
        }

        self.textures.insert(kit.id.clone(), tex);

        Some(tex)
    }

    fn static_vao(&self, data: &[f32], attrs: &[(u32, i32, i32)], bytes: i32, count: i32) -> Option<Vao> {
        let gl = &self.gl;
        unsafe {
            let vao = gl.create_vertex_array().ok()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(gl.create_buffer().ok()?));
            upload(gl, data, glow::STATIC_DRAW);
            attribs(gl, attrs, bytes);
            gl.bind_vertex_array(None);

            Some(Vao { vao, count })
        }
    }

    fn mesh_vao(&self, data: &[f32]) -> Option<Vao> {
        let attrs = [(0, 3, 0), (1, 2, 3), (2, 3, 5), (3, 4, 8)];

        self.static_vao(data, &attrs, (STRIDE * 4) as i32, (data.len() / STRIDE) as i32)
    }

    fn halo_vao(&self, halos: &[Halo]) -> Option<Vao> {
        let data: Vec<f32> = halos
            .iter()
            .flat_map(|h| {
                let c = rgb(h.color);

                [h.pos[0], h.pos[1], h.pos[2], c[0], c[1], c[2], h.size].map(|v| v as f32)
            })
            .collect();

        self.static_vao(&data, &[(0, 3, 0), (1, 3, 3), (2, 1, 6)], 28, halos.len() as i32)
    }

    fn ensure_mesh(&mut self, scene: &Scene) {
        if self.meshes.contains_key(&scene.key) {
            return;
        }

        let m = &scene.mesh;
        let parts = (self.mesh_vao(&m.solid), self.mesh_vao(&m.trans), self.halo_vao(&m.halos));
        if let (Some(solid), Some(trans), Some(halos)) = parts {
            self.meshes.insert(scene.key.clone(), MeshVaos { solid, trans, halos });
        }
    }

    fn particles_for(&mut self, count: i32) -> Option<NativeVertexArray> {
        if let Some(v) = self.particles.get(&count) {
            return Some(*v);
        }

        let seeds: Vec<f32> = (0..count * 4).map(|_| fastrand::f32()).collect();
        let vao = self.static_vao(&seeds, &[(0, 4, 0)], 16, count)?.vao;
        self.particles.insert(count, vao);

        Some(vao)
    }

    fn camera(view: &View) -> Cam {
        let target = [0.0, view.look_y, 0.0];
        let eye = [
            view.pitch.cos() * view.yaw.sin() * view.dist,
            target[1] + view.pitch.sin() * view.dist,
            view.pitch.cos() * view.yaw.cos() * view.dist,
        ];
        let proj = perspective(view.fov, view.w as f64 / view.h as f64, 1.0, 400.0, view.shift);
        let vp: Mat = multiply(&proj, &look_at(eye, target));

        Cam { eye: f3(eye), vp: to_f32(&vp), inv: to_f32(&invert(&vp)) }
    }

    fn u1(&self, p: &Program, name: &'static str, v: f64) {
        unsafe { self.gl.uniform_1_f32(p.loc(&self.gl, name).as_ref(), v as f32) }
    }

    fn u3(&self, p: &Program, name: &'static str, v: &[f32; 3]) {
        unsafe { self.gl.uniform_3_f32_slice(p.loc(&self.gl, name).as_ref(), v) }
    }

    fn m4(&self, p: &Program, name: &'static str, v: &[f32; 16]) {
        unsafe { self.gl.uniform_matrix_4_f32_slice(p.loc(&self.gl, name).as_ref(), false, v) }
    }

    fn i1(&self, p: &Program, name: &'static str, v: i32) {
        unsafe { self.gl.uniform_1_i32(p.loc(&self.gl, name).as_ref(), v) }
    }

    fn draw_sky(&self, cam: &Cam, scene: &Scene, time: f64) {
        let gl = &self.gl;
        let p = &self.sky;
        let s = &scene.sky;
        unsafe { gl.use_program(Some(p.prog)) };
        self.m4(p, "uInvViewProj", &cam.inv);
        self.u3(p, "uCam", &cam.eye);
        self.u1(p, "uTime", time);
        for (name, v) in [("uTop", &s.top), ("uHorizon", &s.horizon), ("uBelow", &s.below), ("uSunDir", &s.sun_dir), ("uSun", &s.sun)] {
            self.u3(p, name, v);
        }

        for (name, v) in [("uSunSize", s.sun_size), ("uMoon", s.moon), ("uStars", s.stars), ("uAurora", s.aurora)] {
            self.u1(p, name, v);
        }

        unsafe {
            gl.disable(glow::DEPTH_TEST);
            gl.depth_mask(false);
            gl.bind_vertex_array(Some(self.sky_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    fn lit_uniforms(&self, p: &Program, cam: &Cam, scene: &Scene) {
        let s = &scene.sky;
        self.m4(p, "uViewProj", &cam.vp);
        self.u3(p, "uCam", &cam.eye);
        self.u3(p, "uSunDir", &s.light_dir);
        self.u3(p, "uLight", &s.light);
        self.u3(p, "uAmbient", &s.ambient);
        self.u3(p, "uFog", &s.fog);
        self.u1(p, "uFogDensity", s.fog_density);
    }

    fn block_uniforms(&self, cam: &Cam, scene: &Scene, time: f64) {
        let p = &self.block;
        unsafe { self.gl.use_program(Some(p.prog)) };
        self.lit_uniforms(p, cam, scene);
        self.u1(p, "uTime", time);
        self.u1(p, "uFloor", scene.floor);
        self.i1(p, "uTex", 0);
    }

    fn draw_particles(&mut self, cam: &Cam, scene: &Scene, idx: usize, time: f64) {
        let pt = &scene.particles[idx];
        let vao = self.particles_for(pt.count);
        let p = &self.part;
        unsafe { self.gl.use_program(Some(p.prog)) };
        self.m4(p, "uViewProj", &cam.vp);
        self.u1(p, "uTime", time);
        self.u1(p, "uViewH", self.view_h);
        for (name, v) in [
            ("uMode", pt.mode),
            ("uSpeed", pt.speed),
            ("uSway", pt.sway),
            ("uSize", pt.size),
            ("uSpan", pt.span),
            ("uHeight", pt.height),
            ("uGrow", pt.grow),
            ("uOpacity", pt.opacity),
        ] {
            self.u1(p, name, v);
        }

        self.u3(p, "uOrigin", &pt.origin);
        self.u3(p, "uColorA", &pt.color_a);
        self.u3(p, "uColorB", &pt.color_b);

        let dst = match pt.additive {
            true => glow::ONE,
            false => glow::ONE_MINUS_SRC_ALPHA,
        };
        let gl = &self.gl;
        unsafe {
            gl.blend_func(glow::SRC_ALPHA, dst);
            gl.bind_vertex_array(vao);
            gl.draw_arrays(glow::POINTS, 0, pt.count);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        }
    }

    fn ensure_clouds(&mut self) {
        if !self.clouds.is_empty() {
            return;
        }

        let attrs = [(0, 3, 0), (1, 2, 3), (2, 3, 5)];
        let stride = (CLOUD_STRIDE * 4) as i32;
        let vaos: Vec<Vao> = LAYERS
            .iter()
            .filter_map(|l| {
                let data = mesh(l);

                self.static_vao(&data, &attrs, stride, (data.len() / CLOUD_STRIDE) as i32)
            })
            .collect();
        self.clouds = vaos;
    }

    fn cloud_layer(&self, layer: &Layer, vao: &Vao, alpha: f64) {
        let p = &self.cloud;
        let gl = &self.gl;
        self.u1(p, "uHeight", layer.height);
        self.u1(p, "uScale", layer.scale);
        self.u1(p, "uDrift", layer.drift);
        self.u1(p, "uAlpha", layer.alpha * alpha);

        unsafe {
            gl.bind_vertex_array(Some(vao.vao));
            gl.color_mask(false, false, false, false);
            gl.depth_mask(true);
            gl.draw_arrays(glow::TRIANGLES, 0, vao.count);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(false);
            gl.depth_func(glow::LEQUAL);
            gl.draw_arrays(glow::TRIANGLES, 0, vao.count);
            gl.depth_func(glow::LESS);
        }
    }

    fn draw_clouds(&mut self, cam: &Cam, scene: &Scene, time: f64) {
        if scene.sky.cloud_alpha <= 0.0 {
            return;
        }

        self.ensure_clouds();
        let p = &self.cloud;
        unsafe { self.gl.use_program(Some(p.prog)) };
        self.m4(p, "uViewProj", &cam.vp);
        self.u3(p, "uCam", &cam.eye);
        self.u3(p, "uCloud", &scene.sky.cloud);
        self.u3(p, "uFog", &scene.sky.fog);
        self.u1(p, "uFogDensity", scene.sky.fog_density);
        self.u1(p, "uTime", time);
        self.u1(p, "uSpan", SPAN as f64);

        for (layer, vao) in LAYERS.iter().zip(&self.clouds) {
            self.cloud_layer(layer, vao, scene.sky.cloud_alpha);
        }
    }

    fn draw_halos(&self, cam: &Cam, halos: &Vao, time: f64) {
        if halos.count == 0 {
            return;
        }

        let p = &self.halo;
        unsafe { self.gl.use_program(Some(p.prog)) };
        self.m4(p, "uViewProj", &cam.vp);
        self.u1(p, "uViewH", self.view_h);
        self.u1(p, "uTime", time);
        self.u1(p, "uStrength", 0.85);

        let gl = &self.gl;
        unsafe {
            gl.blend_func(glow::ONE, glow::ONE);
            gl.bind_vertex_array(Some(halos.vao));
            gl.draw_arrays(glow::POINTS, 0, halos.count);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        }
    }

    fn entity_pass(&self, target: &Dynamic, data: &[f32], cutoff: f64) {
        if data.is_empty() {
            return;
        }

        self.u1(&self.entity, "uCutoff", cutoff);
        let gl = &self.gl;
        unsafe {
            gl.bind_vertex_array(Some(target.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(target.buffer));
            upload(gl, data, glow::DYNAMIC_DRAW);
            gl.draw_arrays(glow::TRIANGLES, 0, (data.len() / ENTITY_STRIDE) as i32);
        }
    }

    fn draw_entities(&mut self, cam: &Cam, scene: &Scene, time: f64, herd: Option<&Herd>, translucent: bool) {
        let herd = match herd {
            Some(h) if has_mobs(h) => h,
            _ => return,
        };

        let atlas = self.atlas_for(&scene.kit);
        let p = &self.entity;
        unsafe { self.gl.use_program(Some(p.prog)) };
        self.lit_uniforms(p, cam, scene);
        self.i1(p, "uTex", 1);
        unsafe {
            self.gl.active_texture(glow::TEXTURE1);
            self.gl.bind_texture(glow::TEXTURE_2D, atlas);
            self.gl.active_texture(glow::TEXTURE0);
        }

        if !translucent {
            herd_mesh(herd, &scene.kit, time, &mut self.bufs);
            self.entity_pass(&self.ent_solid, &self.bufs.solid, 0.1);

            return;
        }

        self.entity_pass(&self.ent_trans, &self.bufs.trans, 0.01);
    }

    pub fn draw(&mut self, target: &Target, scene: &Scene, view: &View, time: f64, herd: Option<&Herd>) {
        let cam = Self::camera(view);
        self.view_h = target.h as f64;
        self.ensure_mesh(scene);
        let tex = self.texture_for(&scene.textures);
        let gl = self.gl.clone();

        target.begin(&gl);
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::PROGRAM_POINT_SIZE);
            gl.color_mask(true, true, true, true);
        }

        self.draw_sky(&cam, scene, time);
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, tex);
        }

        self.block_uniforms(&cam, scene, time);
        unsafe { gl.disable(glow::BLEND) };
        self.u1(&self.block, "uAlpha", 1.0);
        self.draw_mesh(&scene.key, true);
        self.draw_entities(&cam, scene, time, herd, false);
        self.block_uniforms(&cam, scene, time);

        unsafe {
            gl.enable(glow::BLEND);
            gl.depth_mask(false);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        }

        self.u1(&self.block, "uAlpha", 0.78);
        self.draw_mesh(&scene.key, false);
        self.draw_entities(&cam, scene, time, herd, true);

        if let Some(m) = self.meshes.get(&scene.key) {
            self.draw_halos(&cam, &m.halos, time);
        }

        for i in 0..scene.particles.len() {
            self.draw_particles(&cam, scene, i, time);
        }

        self.draw_clouds(&cam, scene, time);

        unsafe {
            gl.bind_vertex_array(None);
            gl.depth_mask(true);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, None);
            gl.use_program(None);
        }

        target.finish(&gl);
    }

    fn draw_mesh(&self, key: &str, solid: bool) {
        let m = match self.meshes.get(key) {
            Some(m) => m,
            None => return,
        };

        let v = match solid {
            true => &m.solid,
            false => &m.trans,
        };
        unsafe {
            self.gl.bind_vertex_array(Some(v.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, v.count);
        }
    }
}
