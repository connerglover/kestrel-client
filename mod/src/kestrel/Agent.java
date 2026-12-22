package kestrel;

import java.io.File;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.security.ProtectionDomain;
import java.util.HashMap;
import java.util.Map;
import org.objectweb.asm.ClassReader;
import org.objectweb.asm.ClassVisitor;
import org.objectweb.asm.ClassWriter;
import org.objectweb.asm.Label;
import org.objectweb.asm.MethodVisitor;
import org.objectweb.asm.Opcodes;

/**
 * Starts before the game and adds a few calls to its classes while they load.
 * The game's files on disk stay as Mojang made them.
 */
public final class Agent implements ClassFileTransformer {
    // The official names of the classes that get a call, and how many each gets.
    private static final String CLIENT = "ave"; // MinecraftClient
    private static final String GAME_RENDERER = "bfk"; // GameRenderer
    private static final String WORLD_RENDERER = "bfr"; // WorldRenderer
    private static final String CHUNK_BUILDER = "bho"; // ChunkBuilder
    private static final String SPRITE = "bmi"; // Sprite
    private static final String HELD_ITEM = "bfn"; // HeldItemRenderer
    private static final Map<String, Integer> CALLS = new HashMap<String, Integer>();

    static {
        CALLS.put(CLIENT, 1);
        CALLS.put(GAME_RENDERER, 15);
        CALLS.put(WORLD_RENDERER, 4);
        CALLS.put(CHUNK_BUILDER, 1);
        CALLS.put(SPRITE, 1);
        CALLS.put(HELD_ITEM, 1);
    }

    private static final String HOOKS = "kestrel/Hooks";
    private static final String WORLD = "kestrel/World";

    static File folder;

    public static void premain(String options, Instrumentation game) throws Exception {
        folder = new File(Agent.class.getProtectionDomain().getCodeSource().getLocation().toURI()).getParentFile();
        game.addTransformer(new Agent());
    }

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> old, ProtectionDomain domain, byte[] bytes) {
        if (!CALLS.containsKey(name)) {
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
        final int[] made = {0};
        reader.accept(new ClassVisitor(Opcodes.ASM9, writer) {
            @Override
            public MethodVisitor visitMethod(int access, String method, String type, String generic, String[] errors) {
                MethodVisitor next = super.visitMethod(access, method, type, generic, errors);
                return new Calls(next, name + "." + method + type, made);
            }
        }, 0);
        if (made[0] != CALLS.get(name)) {
            throw new IllegalStateException("It has " + made[0] + " of the expected places.");
        }
        return writer.toByteArray();
    }

    /** Adds the calls that belong to one method. Most methods get none. */
    private static final class Calls extends MethodVisitor {
        private final String id;
        private final int[] made;

        Calls(MethodVisitor next, String id, int[] made) {
            super(Opcodes.ASM9, next);
            this.id = id;
            this.made = made;
        }

        private void call(String owner, String name, String type) {
            made[0]++;
            super.visitMethodInsn(Opcodes.INVOKESTATIC, owner, name, type, false);
        }

        /** if (the call answers yes) return; */
        private void leave(String name, String type) {
            call(WORLD, name, type);
            Label on = new Label();
            super.visitJumpInsn(Opcodes.IFEQ, on);
            super.visitInsn(Opcodes.RETURN);
            super.visitLabel(on);
            super.visitFrame(Opcodes.F_SAME, 0, null, 0, null);
            super.visitInsn(Opcodes.NOP);
        }

        @Override
        public void visitCode() {
            super.visitCode();
            switch (id) {
                case "ave.a(Laxu;)V": // setScreen: screen = Hooks.screen(screen)
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call(HOOKS, "screen", "(Ljava/lang/Object;)Ljava/lang/Object;");
                    super.visitTypeInsn(Opcodes.CHECKCAST, "axu");
                    super.visitVarInsn(Opcodes.ASTORE, 1);
                    break;
                case "bfk.a(IFJ)V": // renderWorld
                    call(WORLD, "begin", "()V");
                    break;
                case "bfk.e(F)V": // bobView
                    super.visitInsn(Opcodes.ICONST_1);
                    call(WORLD, "bob", "(Z)V");
                    break;
                case "bfk.f(F)V": // transformCamera
                    super.visitVarInsn(Opcodes.FLOAD, 1);
                    call(WORLD, "place", "(F)V");
                    break;
                case "bfn.a(F)V": // renderArmHoldingItem
                    leave("handless", "()Z");
                    break;
                case "bfr.a(FI)V": // renderSky
                case "bfk.a(Lbfr;FI)V": // renderClouds
                case "bfr.a(Lbfx;Lbfd;Lpk;F)V": // drawBlockDamage
                    leave("skip", "()Z");
                    break;
                case "bfr.a(Ladf;)V": // renderLayer
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    leave("layer", "(Ljava/lang/Object;)Z");
                    break;
                case "bfr.b(IIIIII)V": // updateBlock
                    for (int i = 1; i <= 6; i++) {
                        super.visitVarInsn(Opcodes.ILOAD, i);
                    }
                    call(WORLD, "changed", "(IIIIII)V");
                    break;
                case "bho.a(Ladf;Lbfd;Lbht;Lbhq;)Lcom/google/common/util/concurrent/ListenableFuture;": // upload
                    for (int i = 1; i <= 3; i++) {
                        super.visitVarInsn(Opcodes.ALOAD, i);
                    }
                    call(WORLD, "mesh", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V");
                    break;
                default:
                    break;
            }
        }

        @Override
        public void visitLdcInsn(Object value) {
            // Names of the steps that the game times while it draws the world.
            if (id.equals("bfk.a(IFJ)V")) {
                if ("camera".equals(value)) {
                    call(WORLD, "clear", "()V");
                } else if ("frustum".equals(value)) {
                    call(WORLD, "camera", "()V");
                } else if ("hand".equals(value)) {
                    super.visitVarInsn(Opcodes.FLOAD, 2);
                    call(WORLD, "keep", "(F)V");
                }
            }
            super.visitLdcInsn(value);
        }

        @Override
        public void visitInsn(int code) {
            if (code == Opcodes.FRETURN && id.equals("bfk.a(FZ)F")) { // getFov
                super.visitVarInsn(Opcodes.ILOAD, 2);
                call(WORLD, "fov", "(FZ)F");
            }
            if (code == Opcodes.RETURN) {
                switch (id) {
                    case "bfk.a(IFJ)V": // renderWorld
                        call(WORLD, "finish", "()V");
                        break;
                    case "bfk.e(F)V": // bobView
                        super.visitInsn(Opcodes.ICONST_0);
                        call(WORLD, "bob", "(Z)V");
                        break;
                    case "bfk.a(FJ)V": // render
                        call(HOOKS, "frame", "()V");
                        break;
                    case "bfk.a(IF)V": // renderFog
                        call(WORLD, "fog", "()V");
                        break;
                    case "bfr.a(Ladf;)V": // renderLayer
                        super.visitMethodInsn(Opcodes.INVOKESTATIC, WORLD, "layered", "()V", false);
                        break;
                    case "bmi.j()V": // update
                        super.visitVarInsn(Opcodes.ALOAD, 0);
                        super.visitVarInsn(Opcodes.ALOAD, 0);
                        super.visitFieldInsn(Opcodes.GETFIELD, "bmi", "h", "I");
                        super.visitVarInsn(Opcodes.ALOAD, 0);
                        super.visitFieldInsn(Opcodes.GETFIELD, "bmi", "k", "Lboa;");
                        call(WORLD, "sprite", "(Ljava/lang/Object;ILjava/lang/Object;)V");
                        break;
                    default:
                        break;
                }
            }
            super.visitInsn(code);
        }
    }
}
