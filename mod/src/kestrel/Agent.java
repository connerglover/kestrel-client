package kestrel;

import java.io.File;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.security.ProtectionDomain;
import org.objectweb.asm.ClassReader;
import org.objectweb.asm.ClassVisitor;
import org.objectweb.asm.ClassWriter;
import org.objectweb.asm.MethodVisitor;
import org.objectweb.asm.Opcodes;

/**
 * Starts before the game and adds a few calls to its classes while they load.
 * The game's files on disk stay as Mojang made them.
 */
public final class Agent implements ClassFileTransformer {
    // The official names of the classes and methods that get a call.
    private static final String CLIENT = "ave"; // MinecraftClient
    private static final String SET_SCREEN = "a(Laxu;)V"; // setScreen(Screen)
    private static final String GAME_RENDERER = "bfk"; // GameRenderer
    private static final String RENDER = "a(FJ)V"; // render(float, long)
    private static final String HOOKS = "kestrel/Hooks";

    static File folder;

    public static void premain(String options, Instrumentation game) throws Exception {
        folder = new File(Agent.class.getProtectionDomain().getCodeSource().getLocation().toURI()).getParentFile();
        game.addTransformer(new Agent());
    }

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> old, ProtectionDomain domain, byte[] bytes) {
        if (!CLIENT.equals(name) && !GAME_RENDERER.equals(name)) {
            return null;
        }
        try {
            return change(name, bytes);
        } catch (Throwable problem) {
            Hooks.say("Could not add Kestrel to " + name + ". " + problem);
            return null;
        }
    }

    static byte[] change(final String name, byte[] bytes) {
        ClassReader reader = new ClassReader(bytes);
        ClassWriter writer = new ClassWriter(reader, ClassWriter.COMPUTE_MAXS);
        final int[] found = {0};
        reader.accept(new ClassVisitor(Opcodes.ASM9, writer) {
            @Override
            public MethodVisitor visitMethod(int access, String method, String type, String generic, String[] errors) {
                MethodVisitor next = super.visitMethod(access, method, type, generic, errors);
                String id = method + type;
                if (name.equals(CLIENT) && id.equals(SET_SCREEN)) {
                    found[0]++;
                    return new MethodVisitor(Opcodes.ASM9, next) {
                        @Override
                        public void visitCode() {
                            super.visitCode();
                            // screen = Hooks.screen(screen)
                            visitVarInsn(Opcodes.ALOAD, 1);
                            visitMethodInsn(Opcodes.INVOKESTATIC, HOOKS, "screen",
                                    "(Ljava/lang/Object;)Ljava/lang/Object;", false);
                            visitTypeInsn(Opcodes.CHECKCAST, "axu");
                            visitVarInsn(Opcodes.ASTORE, 1);
                        }
                    };
                }
                if (name.equals(GAME_RENDERER) && id.equals(RENDER)) {
                    found[0]++;
                    return new MethodVisitor(Opcodes.ASM9, next) {
                        @Override
                        public void visitInsn(int code) {
                            if (code == Opcodes.RETURN) {
                                visitMethodInsn(Opcodes.INVOKESTATIC, HOOKS, "frame", "()V", false);
                            }
                            super.visitInsn(code);
                        }
                    };
                }
                return next;
            }
        }, 0);
        if (found[0] != 1) {
            throw new IllegalStateException("The expected method is missing.");
        }
        return writer.toByteArray();
    }
}
