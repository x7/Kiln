use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::Launcher;
use crate::instance::Loader;
use crate::net::Download;
use crate::version;

const FEATHER: &str = "https://maven.ornithemc.net/releases/net/ornithemc/feather";

const REV: u32 = 2;

const SPEC: &str = "
title F c ~gui/screen/TitleScreen
title M c ~gui/screens/TitleScreen
render F m ~gui/screen/TitleScreen,~gui/screen/Screen render (IIF)V
render M m ~gui/screens/TitleScreen,~gui/screens/Screen render (IIF)V
render M m ~gui/screens/TitleScreen,~gui/screens/Screen render (Lcom/mojang/blaze3d/vertex/PoseStack;IIF)V
render M m ~gui/screens/TitleScreen,~gui/screens/Screen render (L~gui/GuiGraphics;IIF)V
render M m ~gui/screens/TitleScreen,~gui/screens/Screen extractRenderState (L~gui/GuiGraphicsExtractor;IIF)V
click F m ~gui/screen/TitleScreen,~gui/screen/Screen mouseClicked (III)V
click F m ~gui/screen/TitleScreen,~gui/screen/Screen mouseClicked (DDI)Z
click M m ~gui/screens/TitleScreen,~gui/screens/Screen,~gui/components/events/AbstractContainerEventHandler,~gui/components/events/ContainerEventHandler,~gui/components/events/GuiEventListener mouseClicked (DDI)Z
click M m ~gui/screens/TitleScreen,~gui/screens/Screen,~gui/components/events/AbstractContainerEventHandler,~gui/components/events/ContainerEventHandler,~gui/components/events/GuiEventListener mouseClicked (L~input/MouseButtonEvent;Z)Z
key F m ~gui/screen/TitleScreen,~gui/screen/Screen keyPressed (CI)V
key F m ~gui/screen/TitleScreen,~gui/screen/Screen keyPressed (III)Z
key M m ~gui/screens/TitleScreen,~gui/screens/Screen,~gui/components/events/AbstractContainerEventHandler,~gui/components/events/ContainerEventHandler,~gui/components/events/GuiEventListener keyPressed (III)Z
key M m ~gui/screens/TitleScreen,~gui/screens/Screen,~gui/components/events/AbstractContainerEventHandler,~gui/components/events/ContainerEventHandler,~gui/components/events/GuiEventListener keyPressed (L~input/KeyEvent;)Z
type F m ~gui/screen/TitleScreen,~gui/screen/Screen charTyped (CI)Z
type M m ~gui/screens/TitleScreen,~gui/screens/Screen,~gui/components/events/AbstractContainerEventHandler,~gui/components/events/ContainerEventHandler,~gui/components/events/GuiEventListener charTyped (CI)Z
type M m ~gui/screens/TitleScreen,~gui/screens/Screen,~gui/components/events/AbstractContainerEventHandler,~gui/components/events/ContainerEventHandler,~gui/components/events/GuiEventListener charTyped (L~input/CharacterEvent;)Z
width F f ~gui/screen/Screen width
width M f ~gui/screens/Screen width
height F f ~gui/screen/Screen height
height M f ~gui/screens/Screen height
mc F f ~gui/screen/Screen minecraft
mc M f ~gui/screens/Screen minecraft
font F f ~gui/screen/Screen textRenderer
font M f ~gui/screens/Screen font
buttons F f ~gui/screen/Screen buttons
buttons M f ~gui/screens/Screen buttons
buttons M f ~gui/screens/Screen renderables
widget F c ~gui/widget/ButtonWidget
widget M c ~gui/components/AbstractWidget
w.x F f ~gui/widget/ButtonWidget x
w.x M f ~gui/components/AbstractWidget x
w.y F f ~gui/widget/ButtonWidget y
w.y M f ~gui/components/AbstractWidget y
w.w F f ~gui/widget/ButtonWidget width
w.w M f ~gui/components/AbstractWidget width
w.h F f ~gui/widget/ButtonWidget height
w.h M f ~gui/components/AbstractWidget height
w.msg F f ~gui/widget/ButtonWidget message
w.msg M f ~gui/components/AbstractWidget message
w.visible F f ~gui/widget/ButtonWidget visible
w.visible M f ~gui/components/AbstractWidget visible
w.active F f ~gui/widget/ButtonWidget active
w.active M f ~gui/components/AbstractWidget active
fontw F m ~render/TextRenderer getWidth (Ljava/lang/String;)I
fontw M m ~gui/Font width (Ljava/lang/String;)I
text.g M m ~gui/GuiGraphics drawString (L~gui/Font;Ljava/lang/String;IIIZ)I
text.g M m ~gui/GuiGraphics drawString (L~gui/Font;Ljava/lang/String;IIIZ)V
text.g M m ~gui/GuiGraphicsExtractor text (L~gui/Font;Ljava/lang/String;IIIZ)V
text.pose M m ~gui/Font draw (Lcom/mojang/blaze3d/vertex/PoseStack;Ljava/lang/String;FFI)I
text.plain M m ~gui/Font draw (Ljava/lang/String;FFI)I
text.plain F m ~render/TextRenderer draw (Ljava/lang/String;III)V
text.plain F m ~render/TextRenderer draw (Ljava/lang/String;III)I
text.plain F m ~render/TextRenderer draw (Ljava/lang/String;FFI)I
fill.g M m ~gui/GuiGraphics fill (IIIII)V
fill.g M m ~gui/GuiGraphicsExtractor fill (IIIII)V
fill.pose M m ~gui/GuiComponent fill (Lcom/mojang/blaze3d/vertex/PoseStack;IIIII)V
fill.plain M m ~gui/GuiComponent fill (IIIII)V
fill.plain F m ~gui/GuiElement fill (IIIII)V
fill.grad F m ~gui/GuiElement fillGradient (IIIIII)V
pose.g M m ~gui/GuiGraphics pose ()Lcom/mojang/blaze3d/vertex/PoseStack;
pose.g M m ~gui/GuiGraphics pose ()Lorg/joml/Matrix3x2fStack;
pose.g M m ~gui/GuiGraphicsExtractor pose ()Lorg/joml/Matrix3x2fStack;
pose.push M m com/mojang/blaze3d/vertex/PoseStack pushPose ()V
pose.pop M m com/mojang/blaze3d/vertex/PoseStack popPose ()V
pose.scale M m com/mojang/blaze3d/vertex/PoseStack scale (FFF)V
bg.pan M m ~gui/screens/TitleScreen,~gui/screens/Screen renderPanorama (L~gui/GuiGraphics;F)V
bg.pan M m ~gui/screens/TitleScreen,~gui/screens/Screen extractPanorama (L~gui/GuiGraphicsExtractor;F)V
bg.field M f ~gui/screens/TitleScreen panorama
bg.field F f ~gui/screen/TitleScreen PANORAMA_LOCATIONS
bg.sky F m ~gui/screen/TitleScreen drawBackground (IIF)V
bg.dirt F m ~gui/screen/Screen renderBackground ()V
mc.open F m ~Minecraft openScreen (L~gui/screen/Screen;)V
mc.open M m ~Minecraft setScreen (L~gui/screens/Screen;)V
mc.gui M f ~Minecraft gui
gui.open M m ~gui/Gui setScreen (L~gui/screens/Screen;)V
mc.user F f ~Minecraft session
mc.user M f ~Minecraft user
mc.dir M f ~Minecraft gameDirectory
mc.keys M f ~Minecraft profileKeyPairManager
keys.create M m ~multiplayer/ProfileKeyPairManager create *
keys.empty M f ~multiplayer/ProfileKeyPairManager EMPTY_KEY_MANAGER
mc.report M f ~Minecraft reportingContext
report.create M m ~multiplayer/chat/report/ReportingContext create *
report.local M m ~multiplayer/chat/report/ReportEnvironment local *
mc.props M f ~Minecraft userPropertiesFuture
mc.profile M f ~Minecraft profileFuture
connect.start M m ~gui/screens/ConnectScreen startConnecting *
connect F c ~gui/screen/ConnectScreen
connect M c ~gui/screens/ConnectScreen
build.addr M c ~multiplayer/resolver/ServerAddress
build.data M c ~multiplayer/ServerData
build.event M c ~input/MouseButtonEvent
build.info M c ~input/MouseButtonInfo
ev.x M m ~input/MouseButtonEvent x ()D
ev.y M m ~input/MouseButtonEvent y ()D
ev.button M m ~input/MouseButtonEvent button ()I
left M f com/mojang/blaze3d/platform/InputConstants MOUSE_BUTTON_LEFT
kev.key M m ~input/KeyEvent key ()I
target M m ~Minecraft getMainRenderTarget ()Lcom/mojang/blaze3d/pipeline/RenderTarget;
mc.gr M f ~Minecraft gameRenderer
target.gr M m ~renderer/GameRenderer mainRenderTarget ()Lcom/mojang/blaze3d/pipeline/RenderTarget;
target.color M f com/mojang/blaze3d/pipeline/RenderTarget colorTexture
target.w M f com/mojang/blaze3d/pipeline/RenderTarget width
target.h M f com/mojang/blaze3d/pipeline/RenderTarget height
gltex.id M m com/mojang/blaze3d/opengl/GlTexture glId ()I
gltex.id M m com/mojang/renderpearl/backend/opengl/GlTexture glId ()I
cev.cp M m ~input/CharacterEvent codepoint ()I
";

#[derive(Clone, Copy, PartialEq)]
enum Family {
    Feather,
    Mojang,
}

struct Alt {
    key: String,
    family: Family,
    kind: char,
    owners: Vec<String>,
    name: String,
    desc: String,
}

fn spec() -> Vec<Alt> {
    let mut ret = Vec::new();
    for line in SPEC.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let line = line.replace('~', "net/minecraft/client/");
        let p: Vec<&str> = line.split(' ').collect();
        let family = match p[1] {
            "F" => Family::Feather,
            _ => Family::Mojang,
        };
        ret.push(Alt {
            key: p[0].to_string(),
            family,
            kind: p[2].chars().next().unwrap_or('c'),
            owners: p[3].split(',').map(String::from).collect(),
            name: p.get(4).unwrap_or(&"").to_string(),
            desc: p.get(5).unwrap_or(&"").to_string(),
        });
    }

    ret
}

struct Mem {
    method: bool,
    name: String,
    desc: String,
    off: String,
}

#[derive(Default)]
struct Named {
    classes: HashMap<String, String>,
    members: HashMap<String, Vec<Mem>>,
}

#[derive(Default)]
struct Tr {
    classes: HashMap<String, String>,
    methods: HashMap<(String, String, String), String>,
    fields: HashMap<(String, String), String>,
}

impl Tr {
    fn class(&self, off: &str) -> String {
        self.classes.get(off).cloned().unwrap_or_else(|| off.to_string())
    }

    fn desc(&self, desc: &str) -> String {
        remap(desc, &self.classes)
    }
}

fn remap(desc: &str, map: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(desc.len());
    let mut rest = desc;
    while let Some(pos) = rest.find('L') {
        out.push_str(&rest[..pos]);
        let end = match rest[pos..].find(';') {
            Some(e) => pos + e,
            None => break,
        };
        let name = &rest[pos + 1..end];
        out.push('L');
        out.push_str(map.get(name).map(String::as_str).unwrap_or(name));
        out.push(';');
        rest = &rest[end + 1..];
    }

    out.push_str(rest);

    out
}

fn java_type(t: &str) -> String {
    let dims = t.matches("[]").count();
    let base = t.trim_end_matches("[]");
    let prim = match base {
        "void" => "V",
        "boolean" => "Z",
        "byte" => "B",
        "char" => "C",
        "short" => "S",
        "int" => "I",
        "long" => "J",
        "float" => "F",
        "double" => "D",
        _ => "",
    };
    let one = match prim.is_empty() {
        true => format!("L{};", base.replace('.', "/")),
        false => prim.to_string(),
    };

    "[".repeat(dims) + &one
}

fn proguard(text: &str) -> Named {
    let mut named = Named::default();
    let mut cur = String::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }

        let (left, obf) = match line.split_once(" -> ") {
            Some(pair) => pair,
            None => continue,
        };

        if !line.starts_with(' ') {
            cur = left.replace('.', "/");
            named.classes.insert(cur.clone(), obf.trim_end_matches(':').replace('.', "/"));
            continue;
        }

        if let Some(m) = proguard_member(left.trim(), obf) {
            named.members.entry(cur.clone()).or_default().push(m);
        }
    }

    named
}

fn proguard_member(left: &str, obf: &str) -> Option<Mem> {
    let left = left.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':');
    let (ty, rest) = left.split_once(' ')?;
    let open = match rest.find('(') {
        Some(o) => o,
        None => return Some(Mem { method: false, name: rest.to_string(), desc: java_type(ty), off: obf.to_string() }),
    };

    let close = rest.find(')')?;
    let args: String = rest[open + 1..close].split(',').filter(|a| !a.is_empty()).map(java_type).collect();

    Some(Mem {
        method: true,
        name: rest[..open].to_string(),
        desc: format!("({args}){}", java_type(ty)),
        off: obf.to_string(),
    })
}

struct Table {
    ns: Vec<String>,
    classes: Vec<Vec<String>>,
    members: Vec<(bool, String, String, Vec<String>)>,
}

impl Table {
    fn col(&self, name: &str) -> Option<usize> {
        self.ns.iter().position(|n| n == name)
    }
}

fn names(cols: &[&str], count: usize) -> Vec<String> {
    let mut ret: Vec<String> = Vec::with_capacity(count);
    for idx in 0..count {
        let n = cols.get(idx).copied().unwrap_or("");
        let n = match n.is_empty() && idx > 0 {
            true => ret[idx - 1].clone(),
            false => n.to_string(),
        };
        ret.push(n);
    }

    ret
}

fn tiny(text: &str) -> Table {
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
    let v2 = head.first() == Some(&"tiny");
    let skip = match v2 {
        true => 3,
        false => 1,
    };
    let ns: Vec<String> = head.iter().skip(skip).map(|s| s.to_string()).collect();
    let mut t = Table { ns, classes: Vec::new(), members: Vec::new() };
    let count = t.ns.len();
    let mut owner = String::new();

    for line in lines {
        let p: Vec<&str> = line.split('\t').collect();
        if v2 {
            tiny2_line(&mut t, &p, count, &mut owner);
            continue;
        }

        match p[0] {
            "CLASS" => t.classes.push(names(&p[1..], count)),
            "FIELD" | "METHOD" if p.len() > 3 => {
                t.members.push((p[0] == "METHOD", p[1].to_string(), p[2].to_string(), names(&p[3..], count)));
            }
            _ => {}
        }
    }

    t
}

fn tiny2_line(t: &mut Table, p: &[&str], count: usize, owner: &mut String) {
    if p.first() == Some(&"c") {
        let n = names(&p[1..], count);
        *owner = n[0].clone();
        t.classes.push(n);
        return;
    }

    if p.len() < 4 || !p[0].is_empty() || (p[1] != "m" && p[1] != "f") {
        return;
    }

    t.members.push((p[1] == "m", owner.clone(), p[2].to_string(), names(&p[3..], count)));
}

fn feather_named(t: &Table) -> Option<Named> {
    let off = t.col("official")?;
    let nm = t.col("named")?;
    let to_named: HashMap<String, String> = t.classes.iter().map(|c| (c[off].clone(), c[nm].clone())).collect();
    let mut named = Named::default();
    for c in &t.classes {
        named.classes.insert(c[nm].clone(), c[off].clone());
    }

    for (method, owner, desc, n) in &t.members {
        let o = to_named.get(owner).cloned().unwrap_or_else(|| owner.clone());
        let m = Mem { method: *method, name: n[nm].clone(), desc: remap(desc, &to_named), off: n[off].clone() };
        named.members.entry(o).or_default().push(m);
    }

    Some(named)
}

fn tiny_tr(t: &Table, target: &str) -> Option<Tr> {
    let off = t.col("official")?;
    let tg = t.col(target)?;
    let mut tr = Tr::default();
    for c in &t.classes {
        tr.classes.insert(c[off].clone(), c[tg].clone());
    }

    for (method, owner, desc, n) in &t.members {
        add_member(&mut tr, *method, owner, &n[off], desc, &n[tg]);
    }

    Some(tr)
}

fn add_member(tr: &mut Tr, method: bool, owner: &str, name: &str, desc: &str, target: &str) {
    if method {
        tr.methods.insert((owner.to_string(), name.to_string(), desc.to_string()), target.to_string());
        return;
    }

    tr.fields.insert((owner.to_string(), name.to_string()), target.to_string());
}

fn split_last(s: &str) -> (&str, &str) {
    s.rsplit_once('/').unwrap_or(("", s))
}

fn srg(text: &str) -> Tr {
    let mut tr = Tr::default();
    for line in text.lines() {
        let p: Vec<&str> = line.split_whitespace().collect();
        match p.first().copied() {
            Some("CL:") if p.len() >= 3 => {
                tr.classes.insert(p[1].to_string(), p[2].to_string());
            }
            Some("FD:") if p.len() >= 3 => {
                let (o, n) = split_last(p[1]);
                add_member(&mut tr, false, o, n, "", split_last(p[2]).1);
            }
            Some("MD:") if p.len() >= 5 => {
                let (o, n) = split_last(p[1]);
                add_member(&mut tr, true, o, n, p[2], split_last(p[3]).1);
            }
            _ => {}
        }
    }

    tr
}

fn tsrg(text: &str) -> Tr {
    let mut tr = Tr::default();
    let mut owner = String::new();
    let mut lines = text.lines().peekable();
    let mut cols = 2;
    if let Some(head) = lines.peek().filter(|l| l.starts_with("tsrg2")) {
        cols = head.split_whitespace().count() - 1;
        lines.next();
    }

    for line in lines {
        if line.starts_with("\t\t") || line.trim().is_empty() {
            continue;
        }

        let p: Vec<&str> = line.split_whitespace().collect();
        if !line.starts_with('\t') {
            owner = p[0].to_string();
            tr.classes.insert(owner.clone(), p.get(1).unwrap_or(&p[0]).to_string());
            continue;
        }

        tsrg_member(&mut tr, &owner, &p, cols);
    }

    tr
}

fn tsrg_member(tr: &mut Tr, owner: &str, p: &[&str], cols: usize) {
    let method = p.get(1).is_some_and(|d| d.starts_with('('));
    if method && p.len() > 2 {
        add_member(tr, true, owner, p[0], p[1], p[2]);
        return;
    }

    let target = match p.len() > cols {
        true => p.get(2),
        false => p.get(1),
    };
    add_member(tr, false, owner, p[0], "", target.unwrap_or(&p[0]));
}

fn u16_at(b: &[u8], pos: usize) -> Option<usize> {
    Some(u16::from_be_bytes([*b.get(pos)?, *b.get(pos + 1)?]) as usize)
}

fn u32_at(b: &[u8], pos: usize) -> Option<usize> {
    Some(u32::from_be_bytes([*b.get(pos)?, *b.get(pos + 1)?, *b.get(pos + 2)?, *b.get(pos + 3)?]) as usize)
}

struct Pool {
    utf: HashMap<usize, String>,
    class: HashMap<usize, usize>,
    end: usize,
}

impl Pool {
    fn class_name(&self, idx: usize) -> Option<String> {
        self.utf.get(self.class.get(&idx)?).cloned()
    }
}

fn pool(b: &[u8]) -> Option<Pool> {
    let count = u16_at(b, 8)?;
    let mut ret = Pool { utf: HashMap::new(), class: HashMap::new(), end: 10 };
    let mut idx = 1;
    while idx < count {
        let pos = ret.end;
        let tag = *b.get(pos)?;
        let (size, wide) = match tag {
            1 => (3 + u16_at(b, pos + 1)?, false),
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => (5, false),
            5 | 6 => (9, true),
            7 | 8 | 16 | 19 | 20 => (3, false),
            15 => (4, false),
            _ => return None,
        };
        if tag == 1 {
            ret.utf.insert(idx, String::from_utf8_lossy(b.get(pos + 3..pos + size)?).into_owned());
        }

        if tag == 7 {
            ret.class.insert(idx, u16_at(b, pos + 1)?);
        }

        ret.end += size;
        idx += 1 + wide as usize;
    }

    Some(ret)
}

fn class_members(b: &[u8]) -> Option<Vec<Mem>> {
    let p = pool(b)?;
    let mut pos = p.end + 6;
    pos += 2 + 2 * u16_at(b, pos)?;
    let mut ret = Vec::new();
    for method in [false, true] {
        let n = u16_at(b, pos)?;
        pos += 2;
        for _ in 0..n {
            let name = p.utf.get(&u16_at(b, pos + 2)?)?.clone();
            let desc = p.utf.get(&u16_at(b, pos + 4)?)?.clone();
            pos = skip_attrs(b, pos + 6)?;
            ret.push(Mem { method, off: name.clone(), name, desc });
        }
    }

    Some(ret)
}

fn class_parents(b: &[u8]) -> Option<Vec<String>> {
    let p = pool(b)?;
    let mut ret: Vec<String> = p.class_name(u16_at(b, p.end + 4)?).into_iter().collect();
    for i in 0..u16_at(b, p.end + 6)? {
        ret.extend(p.class_name(u16_at(b, p.end + 8 + 2 * i)?));
    }

    Some(ret)
}

struct Hier {
    zip: RefCell<Option<zip::ZipArchive<std::fs::File>>>,
    parents: RefCell<HashMap<String, Vec<String>>>,
}

impl Hier {
    fn open(jar: &Path) -> Hier {
        let zip = std::fs::File::open(jar).ok().and_then(|f| zip::ZipArchive::new(f).ok());

        Hier { zip: RefCell::new(zip), parents: RefCell::new(HashMap::new()) }
    }

    fn read(&self, cls: &str) -> Option<Vec<u8>> {
        let mut zip = self.zip.borrow_mut();
        let mut entry = zip.as_mut()?.by_name(&format!("{cls}.class")).ok()?;
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok()?;

        Some(buf)
    }

    fn parents(&self, cls: &str) -> Vec<String> {
        if let Some(p) = self.parents.borrow().get(cls) {
            return p.clone();
        }

        let found = self.read(cls).and_then(|b| class_parents(&b)).unwrap_or_default();
        self.parents.borrow_mut().insert(cls.to_string(), found.clone());

        found
    }
}

fn inherited(tr: &Tr, hier: &Hier, owner: &str, name: &str, desc: &str) -> Option<String> {
    let mut queue = VecDeque::from([owner.to_string()]);
    let mut seen = HashSet::new();
    while let Some(cls) = queue.pop_front() {
        if tr.methods.is_empty() || !seen.insert(cls.clone()) {
            continue;
        }

        if let Some(n) = tr.methods.get(&(cls.clone(), name.to_string(), desc.to_string())) {
            return Some(n.clone());
        }

        queue.extend(hier.parents(&cls));
    }

    None
}

fn skip_attrs(b: &[u8], mut pos: usize) -> Option<usize> {
    let n = u16_at(b, pos)?;
    pos += 2;
    for _ in 0..n {
        pos += 6 + u32_at(b, pos + 2)?;
    }

    Some(pos)
}

fn zip_entry(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut entry = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;

    Some(buf)
}

fn zip_text(path: &Path, name: &str) -> Option<String> {
    zip_entry(path, name).map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn scan_jar(jar: &Path, alts: &[Alt]) -> Option<Named> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    zip.by_name("net/minecraft/client/gui/screens/TitleScreen.class").ok()?;
    let owners: HashSet<&String> = alts.iter().filter(|a| a.family == Family::Mojang).flat_map(|a| &a.owners).collect();
    let mut named = Named::default();
    for owner in owners {
        let mut entry = match zip.by_name(&format!("{owner}.class")) {
            Ok(e) => e,
            Err(_) => continue,
        };

        let mut buf = Vec::new();
        if entry.read_to_end(&mut buf).is_err() {
            continue;
        }

        named.classes.insert(owner.clone(), owner.clone());
        named.members.insert(owner.clone(), class_members(&buf).unwrap_or_default());
    }

    Some(named)
}

fn lookup(alt: &Alt, owner: &str, named: &Named, tr: &Tr, hier: &Hier) -> Option<String> {
    let off_owner = named.classes.get(owner)?;
    let rt_owner = tr.class(off_owner);
    if alt.kind == 'c' {
        return Some(rt_owner);
    }

    let list = named.members.get(owner)?;
    let method = alt.kind == 'm';
    let mem = list
        .iter()
        .find(|m| m.method == method && m.name == alt.name && (!method || alt.desc == "*" || m.desc == alt.desc))?;
    let off_desc = remap(&mem.desc, &named.classes);
    let rt_name = match method {
        true => inherited(tr, hier, off_owner, &mem.off, &off_desc),
        false => tr.fields.get(&(off_owner.clone(), mem.off.clone())).cloned(),
    };
    let rt_name = rt_name.unwrap_or_else(|| mem.off.clone());

    Some(format!("{rt_owner} {rt_name} {}", tr.desc(&off_desc)))
}

fn table(alts: &[Alt], src: &Sources, named: &Named, tr: &Tr) -> Vec<(String, String)> {
    let mut keys: Vec<String> = Vec::new();
    let mut found: HashMap<String, Vec<String>> = HashMap::new();
    for alt in alts.iter().filter(|a| a.family == src.family) {
        if !keys.contains(&alt.key) {
            keys.push(alt.key.clone());
        }

        let hit = alt.owners.iter().find_map(|o| lookup(alt, o, named, tr, &src.hier));
        let list = found.entry(alt.key.clone()).or_default();
        if let Some(h) = hit.filter(|h| !list.contains(h)) {
            list.push(h);
        }
    }

    keys.into_iter()
        .filter_map(|k| found.remove(&k).filter(|l| !l.is_empty()).map(|l| (k, l.join("|"))))
        .collect()
}

struct Sources {
    named: Named,
    family: Family,
    runtimes: Vec<(&'static str, Tr)>,
    hier: Hier,
}

fn fnv(s: &str) -> u32 {
    s.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619))
}

fn cache_dir(l: &Launcher) -> PathBuf {
    l.paths.root.join("cache").join("mappings")
}

async fn fetch(l: &Launcher, url: &str, path: PathBuf, sha1: Option<String>) -> Result<PathBuf> {
    l.http.fetch(&Download::new(url, path.clone()).sha1(sha1)).await?;

    Ok(path)
}

async fn feather_jar(l: &Launcher, game: &str) -> Result<PathBuf> {
    let dir = cache_dir(l);
    let meta = dir.join("feather-metadata.xml");
    let fresh = tokio::fs::metadata(&meta).await.ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
    if fresh.is_none_or(|age| age.as_secs() > 7 * 86400) {
        let _ = tokio::fs::remove_file(&meta).await;
    }

    fetch(l, &format!("{FEATHER}/maven-metadata.xml"), meta.clone(), None).await?;
    let xml = tokio::fs::read_to_string(&meta).await?;
    let best = feather_pick(&xml, game).with_context(|| format!("no name mappings for Minecraft {game}"))?;
    let enc = best.replace('+', "%2B");
    let url = format!("{FEATHER}/{enc}/feather-{enc}.jar");

    fetch(l, &url, dir.join(format!("feather-{best}.jar")), None).await
}

fn feather_pick(xml: &str, game: &str) -> Option<String> {
    let builds = xml.split("<version>").skip(1).filter_map(|s| s.split_once("</version>")).map(|(v, _)| v);
    let mut best: Option<(u32, String)> = None;
    for v in builds {
        let (id, build) = match v.split_once("+build.") {
            Some(pair) => pair,
            None => continue,
        };

        if id != game && id != format!("{game}-client") {
            continue;
        }

        let n: u32 = build.parse().unwrap_or(0);
        if best.as_ref().is_none_or(|(b, _)| n > *b) {
            best = Some((n, v.to_string()));
        }
    }

    best.map(|(_, v)| v)
}

async fn named_source(l: &Launcher, game: &str, alts: &[Alt]) -> Result<(Named, Family)> {
    let vanilla = version::load(l, game).await?;
    let maps = vanilla.downloads.as_ref().and_then(|d| d.client_mappings.clone());
    if let Some(art) = maps {
        let path = fetch(l, &art.url, cache_dir(l).join(format!("{game}-client.txt")), art.sha1.clone()).await?;
        let text = tokio::fs::read_to_string(&path).await?;

        return Ok((proguard(&text), Family::Mojang));
    }

    let jar = l.paths.version_jar(vanilla.jar_id());
    if let Some(named) = scan_jar(&jar, alts) {
        return Ok((named, Family::Mojang));
    }

    let fj = feather_jar(l, game).await?;
    let text = zip_text(&fj, "mappings/mappings.tiny").context("feather jar has no mappings")?;
    let named = feather_named(&tiny(&text)).context("feather mappings have no named names")?;

    Ok((named, Family::Feather))
}

fn mcp_dir(libs: &Path, game: &str) -> Option<PathBuf> {
    let root = libs.join("de/oceanlabs/mcp/mcp_config");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).collect();
    dirs.sort();
    dirs.into_iter().rev().find(|d| {
        let n = d.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        n == game || n.starts_with(&format!("{game}-"))
    })
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

fn forge_srg(libs: &Path, game: &str, jars: &[PathBuf]) -> Option<Tr> {
    for jar in jars.iter().filter(|j| j.to_string_lossy().contains("forge")) {
        if let Some(data) = legacy_deobf(jar) {
            return Some(srg(&data));
        }
    }

    let dir = mcp_dir(libs, game)?;
    let files = files_in(&dir);
    if let Some(merged) = files.iter().find(|f| f.to_string_lossy().ends_with("-mappings-merged.txt")) {
        return Some(tsrg(&std::fs::read_to_string(merged).ok()?));
    }

    let zip = files.iter().find(|f| f.extension().is_some_and(|e| e == "zip"))?;
    let text = zip_text(zip, "config/joined.tsrg")?;
    if text.starts_with("tsrg2") {
        return None;
    }

    Some(tsrg(&text))
}

fn legacy_deobf(jar: &Path) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let name = zip.file_names().find(|n| n.starts_with("deobfuscation_data") && n.ends_with(".lzma"))?.to_string();
    let mut raw = Vec::new();
    zip.by_name(&name).ok()?.read_to_end(&mut raw).ok()?;
    let mut out = Vec::new();
    lzma_rs::lzma_decompress(&mut std::io::Cursor::new(raw), &mut out).ok()?;

    Some(String::from_utf8_lossy(&out).into_owned())
}

fn runtimes(loader: Loader, family: Family, libs: &Path, game: &str, jars: &[PathBuf]) -> Vec<(&'static str, Tr)> {
    match loader {
        Loader::Vanilla => vec![("official", Tr::default())],
        Loader::Fabric | Loader::Quilt => {
            let inter = jars.iter().find(|j| j.to_string_lossy().contains("intermediary"));
            let table = inter.and_then(|j| zip_text(j, "mappings/mappings.tiny")).map(|t| tiny(&t));
            match table.and_then(|t| tiny_tr(&t, "intermediary")) {
                Some(tr) => vec![("intermediary", tr)],
                None => vec![("official", Tr::default())],
            }
        }
        Loader::Forge | Loader::NeoForge => {
            let mut ret = Vec::new();
            if let Some(tr) = forge_srg(libs, game, jars) {
                ret.push(("srg", tr));
            }

            if family == Family::Mojang {
                ret.push(("mojmap", Tr::default()));
            }

            ret
        }
    }
}

fn mojmap_named(named: &Named) -> Named {
    let mut ret = Named::default();
    for (k, list) in &named.members {
        let mems = list.iter().map(|m| Mem { method: m.method, name: m.name.clone(), desc: m.desc.clone(), off: m.name.clone() });
        ret.members.insert(k.clone(), mems.collect());
    }

    ret.classes = named.classes.keys().map(|k| (k.clone(), k.clone())).collect();

    ret
}

fn emit(src: &Sources, alts: &[Alt]) -> String {
    let mut lines = vec![format!("ns={}", src.runtimes.len())];
    let plain = mojmap_named(&src.named);
    for (idx, (name, tr)) in src.runtimes.iter().enumerate() {
        let named = match *name {
            "mojmap" => &plain,
            _ => &src.named,
        };
        lines.push(format!("ns.{idx}={name}"));
        for (key, value) in table(alts, src, named, tr) {
            lines.push(format!("s.{idx}.{key}={value}"));
        }
    }

    lines.join("\n") + "\n"
}

pub async fn symbols(l: &Launcher, game: &str, loader: Loader, version_id: &str) -> Result<String> {
    let alts = spec();
    let stamp = format!("{version_id}|{game}|{}|{REV}", fnv(SPEC));
    let cached = l.paths.root.join("agent").join("syms").join(format!("{:08x}.properties", fnv(&stamp)));
    if let Ok(text) = tokio::fs::read_to_string(&cached).await {
        return Ok(text);
    }

    let (named, family) = named_source(l, game, &alts).await?;
    let vanilla = l.paths.version_jar(version::load(l, game).await?.jar_id());
    let profile = version::load(l, version_id).await?;
    let libs = l.paths.libraries();
    let jars: Vec<PathBuf> = profile.library_files(&libs).into_iter().map(|f| f.download.path).collect();
    let game = game.to_string();

    let text = tokio::task::spawn_blocking(move || {
        let runtimes = runtimes(loader, family, &libs, &game, &jars);
        emit(&Sources { named, family, runtimes, hier: Hier::open(&vanilla) }, &alts)
    })
    .await?;

    crate::store::write_atomic(&cached, text.as_bytes()).await?;

    Ok(text)
}
