package kiln.agent;

import java.util.HashSet;
import java.util.Set;

import org.objectweb.asm.ClassReader;
import org.objectweb.asm.ClassVisitor;
import org.objectweb.asm.ClassWriter;
import org.objectweb.asm.Label;
import org.objectweb.asm.MethodVisitor;
import org.objectweb.asm.Opcodes;

final class Uncap {
    private static final int OLD_CAP = 30;
    private static final int NEW_CAP = 60;
    private static final int API = Opcodes.ASM9;

    private Uncap() {
    }

    static byte[] apply(byte[] bytes) {
        ClassReader reader = new ClassReader(bytes);
        Set<String> found = new HashSet<>();
        reader.accept(new Scan(reader.getClassName(), found), 0);
        if(found.size() != 1) {
            return null;
        }

        ClassWriter writer = new ClassWriter(reader, 0);
        reader.accept(new Swap(writer, found), 0);

        return writer.toByteArray();
    }

    private static final class Scan extends ClassVisitor {
        private final String owner;
        private final Set<String> found;

        Scan(String owner, Set<String> found) {
            super(API);
            this.owner = owner;
            this.found = found;
        }

        @Override
        public MethodVisitor visitMethod(int access, String name, String desc, String sig, String[] ex) {
            if(!desc.equals("()I") || (access & Opcodes.ACC_STATIC) != 0) {
                return null;
            }

            return new Shape(owner, () -> found.add(name + desc));
        }
    }

    private static final class Shape extends MethodVisitor {
        private final String owner;
        private final Runnable hit;
        private int caps;
        private int reads;
        private int jumps;
        private int size;

        Shape(String owner, Runnable hit) {
            super(API);
            this.owner = owner;
            this.hit = hit;
        }

        @Override
        public void visitIntInsn(int op, int operand) {
            size++;
            caps += op == Opcodes.BIPUSH && operand == OLD_CAP ? 1 : 0;
        }

        @Override
        public void visitFieldInsn(int op, String fowner, String name, String desc) {
            size++;
            reads += op == Opcodes.GETFIELD && fowner.equals(owner) ? 1 : 0;
        }

        @Override
        public void visitJumpInsn(int op, Label label) {
            size++;
            jumps += op == Opcodes.IFNULL || op == Opcodes.IFNONNULL ? 1 : 0;
        }

        @Override
        public void visitInsn(int op) {
            size++;
        }

        @Override
        public void visitVarInsn(int op, int var) {
            size++;
        }

        @Override
        public void visitEnd() {
            if(caps == 1 && reads >= 2 && jumps >= 2 && size < 24) {
                hit.run();
            }
        }
    }

    private static final class Swap extends ClassVisitor {
        private final Set<String> found;

        Swap(ClassVisitor next, Set<String> found) {
            super(API, next);
            this.found = found;
        }

        @Override
        public MethodVisitor visitMethod(int access, String name, String desc, String sig, String[] ex) {
            MethodVisitor mv = super.visitMethod(access, name, desc, sig, ex);
            if(!found.contains(name + desc)) {
                return mv;
            }

            return new MethodVisitor(API, mv) {
                @Override
                public void visitIntInsn(int op, int operand) {
                    super.visitIntInsn(op, op == Opcodes.BIPUSH && operand == OLD_CAP ? NEW_CAP : operand);
                }
            };
        }
    }
}
