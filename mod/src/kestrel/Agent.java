package kestrel;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.nio.file.Files;
import java.security.ProtectionDomain;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.Map;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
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
    private static final String ITEMS = "bjh"; // ItemRenderer
    private static final String BIPED = "bbj"; // BiPedModel
    private static final String ENTITY = "biv"; // EntityRenderer
    private static final String LIVING = "bjl"; // LivingEntityRenderer
    private static final String HUD = "avo"; // InGameHud
    private static final String DEBUG = "avv"; // DebugHud
    private static final String CHAT = "avt"; // ChatHud
    private static final String PLAYER_LIST = "awh"; // PlayerListHud
    private static final String PARTICLES = "bec"; // ParticleManager
    private static final String PLAYER = "bet"; // AbstractClientPlayerEntity
    private static final String INTERACTION = "bda"; // ClientPlayerInteractionManager
    private static final String KEYS = "avb"; // KeyBinding
    private static final String PISTON = "bhi"; // PistonBlockEntityRenderer
    private static final String FALLING = "bix"; // FallingBlockEntityRenderer
    private static final String MUSHROOMS = "bkz"; // MooshroomMushroomFeatureRenderer
    private static final String CHUNKS = "bcz"; // ClientChunkProvider
    private static final String LIGHTNING = "bjk"; // LightningEntityRenderer
    private static final String LOADING = "avi"; // LoadingScreenRenderer
    private static final String CHAT_SCREEN = "awv"; // ChatScreen
    private static final String ARMOR = "bkn"; // ArmorFeatureRenderer
    private static final String[] EYES = {"blf", "bkw", "bkv"}; // Those of spiders, endermen and dragons
    private static final String DISPATCHER = "biu"; // EntityRenderDispatcher
    private static final String LIVING_ENTITY = "pr"; // LivingEntity
    private static final String SCORES = "auo"; // Scoreboard
    private static final String NETWORK = "bcy"; // ClientPlayNetworkHandler
    private static final Map<String, Integer> CALLS = new HashMap<String, Integer>();

    static {
        for (String eyes : EYES) {
            CALLS.put(eyes, 1);
        }
        CALLS.put("bld", 1); // SlimeFeatureRenderer
        CALLS.put("bjf", 1); // ItemEntityRenderer
        CALLS.put("bkf", 1); // TntEntityRenderer
        CALLS.put("avf", 2); // MouseInput
        CALLS.put("bct", 3); // ModelPart
        CALLS.put("bbr", 6); // PlayerEntityModel
        CALLS.put("avn", 2 + 25); // TextRenderer, and its letters
        CALLS.put("bpx", 2); // SoundSystem
        CALLS.put(ARMOR, 7);
        CALLS.put(CLIENT, 16);
        CALLS.put("bmh", 1); // SpriteAtlasTexture
        CALLS.put("bgd", 1); // BlockRenderManager
        CALLS.put("bnn", 1); // ReloadableResourceManagerImpl
        CALLS.put(BIPED, 2);
        CALLS.put(GAME_RENDERER, 39);
        CALLS.put(WORLD_RENDERER, 18);
        CALLS.put("bdb", 1); // ClientWorld
        CALLS.put(CHUNK_BUILDER, 3);
        CALLS.put(DISPATCHER, 2);
        CALLS.put(LIVING_ENTITY, 4);
        CALLS.put(SCORES, 3);
        CALLS.put(NETWORK, 1);
        CALLS.put(SPRITE, 2);
        CALLS.put(HELD_ITEM, 12);
        CALLS.put(ITEMS, 5);
        CALLS.put(ENTITY, 2);
        CALLS.put(LIVING, 7);
        CALLS.put(HUD, 19);
        CALLS.put(DEBUG, 1);
        CALLS.put(CHAT, 8);
        CALLS.put(PLAYER_LIST, 2);
        CALLS.put(PARTICLES, 3);
        CALLS.put(PLAYER, 1);
        CALLS.put(INTERACTION, 2);
        CALLS.put(KEYS, 1);
        CALLS.put(CHAT_SCREEN, 1);
        CALLS.put(LOADING, 1);
        CALLS.put(PISTON, 1);
        CALLS.put(FALLING, 1);
        CALLS.put(MUSHROOMS, 2);
        CALLS.put(CHUNKS, 5);
        CALLS.put(LIGHTNING, 1);
    }

    /**
     * Calls at the start of a method: the class and name of the call, its type and which values it gets.
     * A is an object, and I, F and D are numbers, each with its place. One that answers yes ends the method there.
     */
    private static final Map<String, String[]> HEADS = new HashMap<String, String[]>();

    private static void head(String method, String call, String type, String values) {
        String owner = method.substring(0, method.indexOf('.'));
        HEADS.put(method, new String[] {call.split(" ")[0], call.split(" ")[1], type, values});
        CALLS.put(owner, CALLS.containsKey(owner) ? CALLS.get(owner) + 1 : 1);
    }

    private static final String EXTRAS = "kestrel/Extras";
    private static final String CROWD = "kestrel/Crowd";
    private static final String BETWEEN = "kestrel/Between";
    private static final String FACES = "kestrel/Faces";
    private static final String WARES = "kestrel/Wares";
    /** Those that draw a creature's shape. */
    private static final java.util.Set<String> SHAPES = new java.util.HashSet<String>();

    private static final String FIXES = "kestrel/Fixes";
    private static final String FREE = "kestrel/Free";
    private static final String SOUND = "paulscode/sound/libraries/LibraryLWJGLOpenAL";
    /** Calls that go somewhere else: the method they are in, the call, where it goes, its type, and how many there are. */
    private static final String[][] SWAPS = {
        {"ave.a(Lbdb;Ljava/lang/String;)V", "atr.d()V", "closes", "(Ljava/lang/Object;)V", "1"}, // connect: clearAll
        {"bpo.w()V", "com/google/common/util/concurrent/Futures.getUnchecked(Ljava/util/concurrent/Future;)Ljava/lang/Object;",
            "last", "(Ljava/util/concurrent/Future;)Ljava/lang/Object;", "1"}, // IntegratedServer.stopRunning
        {"ave.av()V", "java/util/Queue.isEmpty()Z", "none", "(Ljava/util/Queue;)Z", "1"}, // runGameLoop
        {"ave.av()V", "java/util/Queue.poll()Ljava/lang/Object;", "next", "(Ljava/util/Queue;)Ljava/lang/Object;", "1"},
        {"ave.av()V", "bfl.m(I)V", "clear", "(I)V", "1"}, // GlStateManager.clear
        {"ave.av()V", "java/lang/Thread.yield()V", "yield", "()V", "1"},
        {"ave.av()V", "bfw.c(II)V", "show", "(Ljava/lang/Object;II)V", "1"}, // Framebuffer.draw
        {"adm.i()V", "java/util/List.removeAll(Ljava/util/Collection;)Z", "drop", "(Ljava/util/List;Ljava/util/Collection;)Z", "3"},
        {"bew.m()V", "axu.d()Z", "keeps", "(Ljava/lang/Object;)Z", "1"}, // tickMovement: shouldPauseGame
        {"bfk.f(F)V", "bdb.a(Laui;Laui;)Lauh;", "behind", "(Ladm;Laui;Laui;)Lauh;", "1"}, // transformCamera: rayTrace
        {"bfr.a(FI)V", "bdb.X()D", "sky", "(Ljava/lang/Object;)D", "1"}, // renderSky: getHorizonHeight
        {"bfr.a()V", "ahs.b(Z)V", "leaves", "(Ljava/lang/Object;Z)V", "2"}, // reload: LeavesBlock.setGraphics
        {"avo.a(F)V", "bew.cg()I", "slept", "(Ljava/lang/Object;)I", "2"}, // InGameHud.render: getSleepTimer
        {"bfr.a(FI)V", "bmj.a(Ljy;)V", "bind", "(Ljava/lang/Object;Ljava/lang/Object;)V", "2"}, // renderSky: bindTexture
        {"bfk.a(IFJ)V", "bmk.b(ZZ)V", "sharp", "(Ljava/lang/Object;ZZ)V", "2"}, // renderWorld: pushFilter and popFilter
        {"bfk.a(IFJ)V", "bmk.a()V", "smooth", "(Ljava/lang/Object;)V", "2"},
        {"bjh.a(Lzx;Lboq;Lbgr$b;)V", "bmk.b(ZZ)V", "near", "(Ljava/lang/Object;ZZ)V", "1"}, // The same for items
        {"bjh.a(Lzx;Lboq;Lbgr$b;)V", "bmk.a()V", "far", "(Ljava/lang/Object;)V", "1"},
        {"bjf.a(Luz;DDDFF)V", "bmk.b(ZZ)V", "near", "(Ljava/lang/Object;ZZ)V", "1"},
        {"bjf.a(Luz;DDDFF)V", "bmk.a()V", "far", "(Ljava/lang/Object;)V", "1"},
        {"bdd.a()Ljava/lang/String;", "java/net/IDN.toASCII(Ljava/lang/String;)Ljava/lang/String;", "ascii",
            "(Ljava/lang/String;)Ljava/lang/String;", "1"},
        {"bnm.h()Ljava/util/List;", "java/io/File.listFiles(Ljava/io/FileFilter;)[Ljava/io/File;", "packs", // getResourcePacks
            "(Ljava/io/File;Ljava/io/FileFilter;)[Ljava/io/File;", "1"},
        {"bmi.d(I)V", "bml.a(II[[I)[[I", "smaller", "(II[[I)[[I", "1"}, // generateMipmaps
        {SOUND + ".init()V", "org/lwjgl/openal/AL.create()V", "speak", "()V", "1"},
    };

    private static final String TINTS = "kestrel/Tints";
    private static final String JOINS = "kestrel/Connect";
    /** Colors and light of a pack: as above, with the class and the objects that the call gets besides. */
    private static final String[][] PAINTS = {
        {"bgf.a(Ladq;Lafh;Lcj;Lbfd;Ljava/util/List;[FLjava/util/BitSet;Lbgf$b;)V", "bgg.b()Z", "tints", // renderQuadsSmooth
            "(Ljava/lang/Object;Ljava/lang/Object;)Z", "1", TINTS, "2"},
        {"bgf.a(Ladq;Lafh;Lcj;Lcq;IZLbfd;Ljava/util/List;Ljava/util/BitSet;)V", "bgg.b()Z", "tints", // renderQuadsFlat
            "(Ljava/lang/Object;Ljava/lang/Object;)Z", "1", TINTS, "2"},
        {"bgf.a(Ladq;Lafh;Lcj;Lbfd;Ljava/util/List;[FLjava/util/BitSet;Lbgf$b;)V", "afh.a(Ladq;Lcj;I)I", "color",
            "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;I)I", "1", TINTS, ""},
        {"bgf.a(Ladq;Lafh;Lcj;Lcq;IZLbfd;Ljava/util/List;Ljava/util/BitSet;)V", "afh.a(Ladq;Lcj;I)I", "color",
            "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;I)I", "1", TINTS, ""},
        {"bgf.a(Ladq;Lafh;Lcj;Lbfd;Ljava/util/List;[FLjava/util/BitSet;Lbgf$b;)V", "bfd.a(DDD)V", "shine",
            "(Ljava/lang/Object;DDDLjava/lang/Object;)V", "1", JOINS, "17"},
        {"bgf.a(Ladq;Lafh;Lcj;Lcq;IZLbfd;Ljava/util/List;Ljava/util/BitSet;)V", "bfd.a(DDD)V", "shine",
            "(Ljava/lang/Object;DDDLjava/lang/Object;)V", "1", JOINS, "18"},
        {"bht.b(FFFLbhn;)V", "afh.m()Ladf;", "layer", "(Ljava/lang/Object;)Ljava/lang/Object;=adf", "1", JOINS, ""}, // rebuild
        {"bge.a(Ladq;Lalz;Lcj;Lbfd;)Z", "ahv.d(Ladq;Lcj;)I", "blend", // FluidRenderer.render
            "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)I", "1", TINTS, ""},
        {"beo.a(Lcj;)Lbeo;", "afh.d(Ladq;Lcj;)I", "blend", // BlockDustParticle
            "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)I", "1", TINTS, ""},
        {"bjh.a(Lbfd;Ljava/util/List;ILzx;)V", "zw.a(Lzx;I)I", "item", // renderBakedItemQuads: getDisplayColor
            "(Ljava/lang/Object;Ljava/lang/Object;I)I", "1", TINTS, ""},
        {"adm.a(Lpk;F)Laui;", "ady.a(F)I", "sky", "(Ljava/lang/Object;FLjava/lang/Object;)I", "1", TINTS, "0"},
        {"bfk.i(F)V", "adm.f(F)Laui;", "fog", "(Ljava/lang/Object;F)Laui;", "1", TINTS, ""}, // updateFog: getFogColor
        {"bfr.r()V", "bfd.b(IIII)Lbfd;", "end", "(Ljava/lang/Object;IIII)Lbfd;", "4", TINTS, ""}, // renderEndSky
        {"biw.a(Lpp;DDDFF)V", "bfd.b(IIII)Lbfd;", "orb", "(Ljava/lang/Object;IIII)Lbfd;", "4", TINTS, ""},
        {"blc.a(Ltv;FFFFFFF)V", "tv.a(Lzd;)[F", "wool", "(Ljava/lang/Object;)[F", "3", TINTS, ""},
        {"blk.a(Lua;FFFFFFF)V", "tv.a(Lzd;)[F", "collar", "(Ljava/lang/Object;)[F", "1", TINTS, ""},
        {"akv.B()V", "tv.a(Lzd;)[F", "beam", "(Ljava/lang/Object;)[F", "3", TINTS, ""},
        {"bhj.a(Laln;DDDFI)V", "avn.a(Ljava/lang/String;III)I", "sign", // SignBlockEntityRenderer: draw
            "(Ljava/lang/Object;Ljava/lang/String;III)I", "2", TINTS, ""},
        {"bfk.a(Lbfr;FI)V", "avh.e()I", "clouds", "(Ljava/lang/Object;)I", "1", TINTS, ""}, // getCloudMode
        {"bfr.b(FI)V", "avh.e()I", "clouds", "(Ljava/lang/Object;)I", "1", TINTS, ""},
        {"bln.a(Lbet;DDDFF)V", "bet.cc()Z", "main", "(Ljava/lang/Object;)Z", "1", FREE, ""}, // render: isMainPlayer
        {"avo.a(Lavr;F)V", "ave.ac()Lpk;", "owner", "(Ljava/lang/Object;)Lpk;", "2", FREE, ""}, // renderHotbar
        {"avo.d(Lavr;)V", "ave.ac()Lpk;", "owner", "(Ljava/lang/Object;)Lpk;", "2", FREE, ""}, // renderStatusBars
    };
    /** Numbers in the game's code that a pack can change: the method, the number and who knows better. */
    private static final Object[][] NUMBERS = {
        {"abe.a(Ljava/util/Collection;)I", 3694022, "water"}, // The color of a bottle of water
        {"avo.b(Lavr;I)V", 8453920, "level"}, // renderExperienceBar
        {"avo.j()V", 16777215, "boss"}, // renderBossBar
    };

    static {
        for (String[] each : PAINTS) {
            String owner = each[0].substring(0, each[0].indexOf('.'));
            CALLS.put(owner, (CALLS.containsKey(owner) ? CALLS.get(owner) : 0) + Integer.parseInt(each[4]));
        }
        for (Object[] each : NUMBERS) {
            String owner = String.valueOf(each[0]).substring(0, 3);
            CALLS.put(owner, (CALLS.containsKey(owner) ? CALLS.get(owner) : 0) + 1);
        }
        CALLS.put(GAME_RENDERER, CALLS.get(GAME_RENDERER) + 2); // updateFog and updateLightmap
        CALLS.put(PARTICLES, CALLS.get(PARTICLES) + 2); // Both ends of addParticle
        CALLS.put("bdn", 1); // BlockLeakParticle.tick
        CALLS.put(ITEMS, CALLS.get(ITEMS) + 4); // What glows on an item, and three parts of the color of the bar
        CALLS.put("bmc", 1); // ColorMaskTexture
        CALLS.put("ym", 1); // BannerItem
        head("bfk.b(FJ)V", BETWEEN + " world", "(Ljava/lang/Object;F)Z", "A0F1"); // renderWorld
        head("avo.a(F)V", BETWEEN + " hud", "()Z", ""); // InGameHud.render
        head("bfl.a(IIII)V", BETWEEN + " blends", "(II)V", "I0I1"); // GlStateManager.blendFuncSeparate and blendFunc
        head("bfl.b(II)V", BETWEEN + " blends", "(II)V", "I0I1");
        head("bht.a(Lbhq;)V", "kestrel/Terrain built", "(Ljava/lang/Object;Ljava/lang/Object;)V", "A0A1"); // BuiltChunk.setCompiledChunk
        head("bfr.a()V", "kestrel/Terrain look", "()V", ""); // WorldRenderer.reload and scheduleTerrainUpdate
        head("bfr.m()V", "kestrel/Terrain look", "()V", "");
        head("bht.a(Z)V", "kestrel/Terrain dirty", "()V", ""); // BuiltChunk.setNeedsUpdate
        head("bfw.a(Z)V", BETWEEN + " bound", "(Ljava/lang/Object;)Z", "A0"); // Framebuffer.bind
        CALLS.put(GAME_RENDERER, CALLS.get(GAME_RENDERER) + 45); // Eye, and the steps of the world
        CALLS.put("auz", 3); // Camera.update
        CALLS.put("bib", 2); // Frustum
        head("awm.a(Lavr;F)V", "kestrel/Plugins watching", "()Z", ""); // SpectatorHud.render, its bar and its words
        head("awm.a(Lavr;)V", "kestrel/Plugins watching", "()Z", "");
        head("ave.a(J)V", "kestrel/Plugins timed", "()Z", ""); // drawProfilerResults
        head("bfk.h(F)V", "kestrel/Facts keeps", "()Z", ""); // renderDebugCrosshair
        head("bmj.e()V", "kestrel/Moving tick", "()V", ""); // TextureManager.tick
        head("bjh.a(Lzx;Lboq;)V", WARES + " draws", "(Ljava/lang/Object;)V", "A1"); // ItemRenderer.renderItem
        head("bjh.a(Lboq;)V", WARES + " shine", "(Ljava/lang/Object;Ljava/lang/Object;)Z", "A0A1"); // renderGlint
        head("bkn.a(Lpr;FFFFFFFI)V", WARES + " wears", "(Ljava/lang/Object;I)V", "A1I9"); // renderFeature
        head("biu.a(Lpk;DDDFFZ)Z", FACES + " begin", "(Ljava/lang/Object;)V", "A1"); // EntityRenderDispatcher.render
        head("bhc.a(Lakw;DDDFI)V", FACES + " block", "(Ljava/lang/Object;)V", "A1"); // BlockEntityRenderDispatcher.renderEntity
        head("bjl.a(Lpr;DDDFF)V", "kestrel/Limbs turn", "(Ljava/lang/Object;)V", "A1"); // LivingEntityRenderer.render
        head("bky.a(Lpr;FFFFFFF)V", "kestrel/Limbs map", "(Ljava/lang/Object;Ljava/lang/Object;)Z", "A0A1"); // HeldItemRenderer.render
        head("bko.a(Lpr;FFFFFFF)V", EXTRAS + " stuck", "()Z", ""); // StuckArrowsFeatureRenderer.render
        head("bhc.a(Lakw;FI)V", EXTRAS + " furniture", "(Ljava/lang/Object;I)Z", "A1I3"); // BlockEntityRenderDispatcher.renderEntity
        head("bfr.s()V", "kestrel/Still draws", "()V", ""); // preDrawBlockDamage, right after them
        head("bec.a(Lcj;Lalz;)V", EXTRAS + " dust", "()Z", ""); // addBlockBreakParticles
        head("bec.a(Lcj;Lcq;)V", EXTRAS + " dust", "()Z", ""); // addBlockBreakingParticles
        head("avo.e(Lavr;)V", "kestrel/Parts pumpkin", "()Z", ""); // renderPumpkinBlur
        head("avo.b(FLavr;)V", "kestrel/Parts portal", "()Z", ""); // renderNausea
        head("bfr.r()V", "kestrel/Skies ended", "()Z", ""); // renderEndSky
        head("bfn.e(F)V", EXTRAS + " water", "()Z", ""); // renderUnderwaterOverlay
        head("bcy.a(Lhm;)V", EXTRAS + " pushed", "(Ljava/lang/Object;)V", "A1"); // onVelocityUpdate
        head("bcy.a(Lgg;)V", "kestrel/Cut heard", "(Ljava/lang/Object;)V", "A1"); // onCustomPayload
        head("ek.a(Lel;)V", "kestrel/Tape begins", "(Ljava/lang/Object;Ljava/lang/Object;)V", "A0A1"); // setState
        head("adm.i()V", "kestrel/Replay still", "(Ljava/lang/Object;)Z", "A0"); // tickEntities
        head("bdb.c()V", "kestrel/Replay calm", "(Ljava/lang/Object;)Z", "A0"); // ClientWorld.tick
        head("bdb.b(III)V", "kestrel/Replay calm", "(Ljava/lang/Object;)Z", "A0"); // spawnRandomParticles
        head("bec.a()V", "kestrel/Replay calm", "(Ljava/lang/Object;)Z", "A0"); // ParticleManager.tick
        head("avf.a()V", EXTRAS + " closes", "()V", ""); // lockMouse
        head("ave.aw()V", FREE + " idle", "()Z", ""); // doAttack
        head("ave.ax()V", FREE + " idle", "()Z", ""); // doUse
        head("ave.az()V", FREE + " idle", "()Z", ""); // doPick
        head("ave.b(Z)V", FREE + " idle", "()Z", ""); // handleBlockBreaking
        head("avb.a(I)V", FREE + " takes", "(I)Z", "I0"); // onKeyPressed
        head("bew.A()Z", FREE + " camera", "=(Ljava/lang/Object;)Z", "A0"); // isCamera
        head("bfk.a(F)V", FREE + " aims", "(Ljava/lang/Object;F)Z", "A0F1"); // updateTargetedEntity
        head("biu.b(Lpk;DDDFF)V", EXTRAS + " box", "(Ljava/lang/Object;DDDF)Z", "A1D2D4D6F9"); // renderHitbox
        head("bda.a(Lwn;Lpk;)V", EXTRAS + " struck", "(Ljava/lang/Object;Ljava/lang/Object;)V", "A1A2"); // attackEntity
        head("bjl.a(Lpr;DDD)V", EXTRAS + " size", "(Ljava/lang/Object;DDD)V", "A1D2D4D6"); // the place of a creature
        head("bkp.a(Lbet;FFFFFFF)V", "kestrel/Capes worn", "(Ljava/lang/Object;)V", "A1"); // CapeFeatureRenderer.render
        head("bbr.c(F)V", "kestrel/Capes draw", "()Z", ""); // renderCape
        // A call whose type starts with = takes the place of the whole method.
        head("anj.a(Ladg;Ldn;)V", FIXES + " queue", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Z", "A0A1A2");
        head("fh$1.run()V", FIXES + " late", "(Ljava/lang/Object;)Z", "A0"); // NetworkThreadUtils: a packet's task
        head("anj.c()Z", FIXES + " write", "=(Ljava/lang/Object;)Z", "A0"); // saveNextChunk
        head("adm.c(Lads;Lcj;)Z", "kestrel/Lights follow", "=(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Z", "A0A1A2"); // calculateLightAtPos
        head("nq.g(J)I", FIXES + " hash", "=(J)I", "J0");
        head("bmj.c(Ljy;)V", FIXES + " closed", "(Ljava/lang/Object;Ljava/lang/Object;)Z", "A0A1");
        head("bpx.e()V", FIXES + " pause", "(Ljava/lang/Object;)Z", "A0");
        head("bpx.f()V", FIXES + " resume", "(Ljava/lang/Object;)Z", "A0");
        head("avh.a(Lavb;)Z", FIXES + " pressed", "=(Ljava/lang/Object;)Z", "A0");
        head("pk.b(F)I", FIXES + " light", "=(Ljava/lang/Object;)I", "A0"); // getLightmapCoordinates
        head("bln.b(Lbet;)V", FIXES + " arm", "(Ljava/lang/Object;)V", "A0"); // renderRightArm
        head("bct.a(F)V", CROWD + " part", "(Ljava/lang/Object;F)Z", "A0F1"); // ModelPart.render
        head("bjh.a(Lboq;ILzx;)V", CROWD + " item", "(Ljava/lang/Object;ILjava/lang/Object;)Z", "A1I2A3"); // renderBakedItemModel
        head("bfl.E()V", CROWD + " push", "()Z", ""); // GlStateManager.pushMatrix, popMatrix, translate and scale
        head("bfl.F()V", CROWD + " pop", "()Z", "");
        head("bfl.b(FFF)V", CROWD + " move", "(FFF)Z", "F0F1F2");
        head("bfl.a(FFF)V", CROWD + " size", "(FFF)Z", "F0F1F2");
        head("bqs.a(IFF)V", CROWD + " light", "(FF)V", "F1F2"); // GLX.gl13MultiTexCoord2f
        head("biv.a(Lpk;Ljava/lang/String;DDDI)V", CROWD + " label", // renderLabelIfPresent
                "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/String;DDDI)Z", "A0A1A2D3D5D7I9");
        head("bhk.a(FFFLcq;FILcom/mojang/authlib/GameProfile;I)V", "kestrel/Shapes skull", "(I)V", "I6");
        head("pk.Z()V", FIXES + " air", "(Ljava/lang/Object;)Z", "A0"); // spawnSprintingParticles
        head("ave.b(Ljava/lang/String;)V", FIXES + " calm", "()Z", ""); // setGlErrorMessage
        // Boats, crystals, dragons, knots, creatures, minecarts, skulls, armor, lightning, saddles, wool, slimes,
        // the wither's shield and collars
        String[] shapes = {"bhk", "bik", "biq", "bir", "bir", "bir", "bjj", "bjl", "bjm", "bkk", "bkn", "bkn", "bkn", "bkr",
            "bla", "blc", "bld", "blj", "blk"};
        for (String shape : shapes) {
            SHAPES.add(shape);
            CALLS.put(shape, CALLS.containsKey(shape) ? CALLS.get(shape) + 1 : 1);
        }
        CALLS.put("bct", CALLS.get("bct") + 1); // ModelPart.compileList
        CALLS.put("bfo", 1); // ItemModels
        CALLS.put(ITEMS, CALLS.get(ITEMS) + 1); // renderItem
        CALLS.put(ARMOR, CALLS.get(ARMOR) + 1); // renderGlint
        CALLS.put("bmj", CALLS.get("bmj") + 1); // TextureManager.bindTexture
        CALLS.put("bhc", CALLS.get("bhc") + 1); // The end of renderEntity
        CALLS.put(DISPATCHER, CALLS.get(DISPATCHER) + 2); // The two ends of render
        for (String[] each : SWAPS) {
            String owner = each[0].substring(0, each[0].indexOf('.'));
            CALLS.put(owner, (CALLS.containsKey(owner) ? CALLS.get(owner) : 0) + Integer.parseInt(each[4]));
        }
        CALLS.put(NETWORK, CALLS.get(NETWORK) + 2);
        CALLS.put("no", 1); // Lazy
        CALLS.put("bdc", 4); // PlayerListEntry
        CALLS.put(CLIENT, CALLS.get(CLIENT) + 1);
        CALLS.put("bnm$a", 2); // ResourcePackLoader.Entry
        CALLS.put("bha", 2); // BannerBlockEntityRenderer
        // tickStatusEffects, the label of an entity, the creature someone rides, and where the mouse goes in a menu
        CALLS.put("pr", CALLS.get("pr") + 1);
        CALLS.put("biv", CALLS.get("biv") + 6);
        CALLS.put("bjl", CALLS.get("bjl") + 2);
        CALLS.put("avf", CALLS.get("avf") + 1);
    }

    private static final String LETTER = "kestrel/Letters";
    /** TextRenderer: renderDefaultChar, renderUnicodeChar, bindGlyphPage and renderStringAtPos. */
    private static final java.util.List<String> LETTERS =
            Arrays.asList("avn.a(IZ)F", "avn.b(CZ)F", "avn.b(I)V", "avn.a(Ljava/lang/String;Z)V");
    private static final String HOOKS = "kestrel/Hooks";
    private static final String WORLD = "kestrel/World";
    private static final String PLUGINS = "kestrel/Plugins";
    private static final String SHOWN = "kestrel/Particles";
    private static final String NEAR = "kestrel/Near";
    private static final String SPEED = "kestrel/Speed";
    private static final String OLD = "kestrel/Old";
    private static final String EYE = "kestrel/Eye";
    /** GameRenderer.setupCamera and its steps: hurt, bobbing and place. */
    private static final java.util.List<String> CAMERA = Arrays.asList("bfk.a(FI)V", "bfk.d(F)V", "bfk.e(F)V", "bfk.f(F)V");
    private static final Map<String, String> STEERS = new HashMap<String, String>();

    static {
        STEERS.put("bfl.n(I)V", "mode");
        STEERS.put("bfl.D()V", "identity");
        STEERS.put("bfl.b(FFF)V", "move");
        STEERS.put("bfl.b(FFFF)V", "turn");
        STEERS.put("bfl.a(FFF)V", "scale");
        STEERS.put("bfl.a(DDD)V", "scale");
        STEERS.put("org/lwjgl/util/glu/Project.gluPerspective(FFFF)V", "lens");
    }
    private static final String MARKS = "kestrel/Marks";
    /** Steps that the game times itself while it draws the world, and what they are for. See clock.rs. */
    private static final Map<String, Integer> STEPS = new HashMap<String, Integer>();

    static {
        String[] names = {"sky", "prepareterrain", "entities", "outline", "litParticles", "weather", "translucent",
            "aboveClouds", "hand"};
        int[] parts = {4, 1, 3, 0, 4, 4, 5, 4, 0};
        for (int i = 0; i < names.length; i++) {
            STEPS.put(names[i], parts[i]);
        }
    }
    private static final String HELD = "[Ljava/lang/Object;";

    static File folder;

    public static void premain(String options, Instrumentation game) throws Exception {
        File jar = new File(Agent.class.getProtectionDomain().getCodeSource().getLocation().toURI());
        folder = jar.getParentFile();
        try {
            unpack(jar);
        } catch (IOException problem) {
            Hooks.say("Could not unpack Kestrel. " + problem);
        }
        game.addTransformer(new Agent());
        Life.begin();
    }

    /** The jar for other launchers brings its library and plugins inside. They go into the game's folder once. */
    private static void unpack(File jar) throws IOException {
        String library = System.mapLibraryName("kestrel_bridge");
        if (new File(folder, library).isFile()) {
            return;
        }
        try (JarFile all = new JarFile(jar)) {
            String id = all.getManifest().getMainAttributes().getValue("Kestrel-Files");
            if (id == null) {
                return;
            }
            File home = new File("kestrel addon").getAbsoluteFile();
            File place = new File(home, id);
            if (!place.isDirectory()) {
                File[] old = home.listFiles();
                // Under another name until all of it is there.
                File fresh = new File(home, id + "-" + System.nanoTime());
                for (JarEntry one : Collections.list(all.entries())) {
                    String name = one.getName();
                    boolean other = name.contains("kestrel_bridge") && !name.endsWith("/" + library);
                    if (one.isDirectory() || !name.startsWith("addon/") || other) {
                        continue;
                    }
                    File to = new File(fresh, name.substring("addon/".length()));
                    Files.createDirectories(to.getParentFile().toPath());
                    try (InputStream from = all.getInputStream(one)) {
                        Files.copy(from, to.toPath());
                    }
                }
                if (!fresh.renameTo(place) && !place.isDirectory()) {
                    throw new IOException("The folder " + place + " can't be made.");
                }
                remove(old);
            }
            folder = place;
        }
    }

    /** Earlier versions. What a running game still uses stays. */
    private static void remove(File[] all) {
        for (File one : all == null ? new File[0] : all) {
            remove(one.listFiles());
            one.delete();
        }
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
                if (name.equals("no") && method.equals("c")) {
                    made[0]++; // Lazy.get: another thread could see that it is ready before it is.
                    access |= Opcodes.ACC_SYNCHRONIZED;
                }
                MethodVisitor next = super.visitMethod(access, method, type, generic, errors);
                return new Calls(next, name + "." + method + type, made);
            }

            @Override
            public void visitEnd() {
                if (name.equals(CHUNKS)) {
                    visitField(Opcodes.ACC_PRIVATE, "kestrel", HELD, null, null).visitEnd();
                }
                super.visitEnd();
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
        private boolean once;

        Calls(MethodVisitor next, String id, int[] made) {
            super(Opcodes.ASM9, next);
            this.id = id;
            this.made = made;
        }

        private void call(String owner, String name, String type) {
            made[0]++;
            super.visitMethodInsn(Opcodes.INVOKESTATIC, owner, name, type, false);
        }

        /** Put the chunks that Near holds, and the wanted place, on the stack. */
        private void held() {
            super.visitVarInsn(Opcodes.ALOAD, 0);
            super.visitFieldInsn(Opcodes.GETFIELD, CHUNKS, "kestrel", HELD);
        }

        private void place() {
            super.visitVarInsn(Opcodes.ILOAD, 1);
            super.visitVarInsn(Opcodes.ILOAD, 2);
        }

        /** Draw a part of the HUD where the theme wants it, or not at all. */
        private void piece(int which) {
            super.visitIntInsn(Opcodes.BIPUSH, which);
            leave(PLUGINS, "piece", "(I)Z");
        }

        /** if (the call answers yes) return; */
        private void leave(String name, String type) {
            leave(WORLD, name, type);
        }

        private void leave(String owner, String name, String type) {
            call(owner, name, type);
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
            String[] head = HEADS.get(id);
            if (head != null) {
                for (int i = 0; i < head[3].length(); i += 2) {
                    char kind = head[3].charAt(i);
                    super.visitVarInsn(kind == 'J' ? Opcodes.LLOAD : kind == 'A' ? Opcodes.ALOAD : kind == 'I' ? Opcodes.ILOAD
                            : kind == 'F' ? Opcodes.FLOAD : Opcodes.DLOAD, head[3].charAt(i + 1) - '0');
                }
                if (head[2].startsWith("=")) {
                    call(head[0], head[1], head[2].substring(1));
                    super.visitInsn(Opcodes.IRETURN);
                    super.visitFrame(Opcodes.F_SAME, 0, null, 0, null);
                    super.visitInsn(Opcodes.NOP);
                } else if (head[2].endsWith("Z")) {
                    leave(head[0], head[1], head[2]);
                } else {
                    call(head[0], head[1], head[2]);
                }
            }
            switch (id) {
                case "bjh.a(Lbfd;IIIIIIII)V": // renderGuiQuad, with the height and the color
                    for (int part = 0; part < 3; part++) {
                        for (int i = 5; i <= 8; i++) {
                            super.visitVarInsn(Opcodes.ILOAD, i);
                        }
                        super.visitInsn(Opcodes.ICONST_0 + part);
                        call(TINTS, "worn", "(IIIII)I");
                    }
                    for (int i = 8; i >= 6; i--) {
                        super.visitVarInsn(Opcodes.ISTORE, i);
                    }
                    break;
                case "ave.a(Laxu;)V": // setScreen: screen = Hooks.screen(screen)
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call(HOOKS, "screen", "(Ljava/lang/Object;)Ljava/lang/Object;");
                    super.visitTypeInsn(Opcodes.CHECKCAST, "axu");
                    super.visitVarInsn(Opcodes.ASTORE, 1);
                    break;
                case "bbr.a(Lpk;FFFFFF)V": // render
                case "bbr.a()V": // renderRightArm
                case "bbr.b()V": // renderLeftArm
                    super.visitVarInsn(Opcodes.ALOAD, 0);
                    if (id.startsWith("bbr.a(L")) {
                        super.visitVarInsn(Opcodes.ALOAD, 1);
                    } else {
                        super.visitInsn(Opcodes.ACONST_NULL);
                    }
                    call("kestrel/Layers", "begin", "(Ljava/lang/Object;Ljava/lang/Object;)V");
                    break;
                case "bmj.a(Ljy;)V": // TextureManager.bindTexture: id = Faces.swap(id)
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call(FACES, "swap", "(Ljava/lang/Object;)Ljava/lang/Object;");
                    super.visitTypeInsn(Opcodes.CHECKCAST, "jy");
                    super.visitVarInsn(Opcodes.ASTORE, 1);
                    break;
                case "bnn.a(Ljy;)Lbnh;": // getResource
                    call("kestrel/Start", "breathe", "()V");
                    break;
                case "avn.a(Ljava/lang/String;FFIZ)I": // draw
                case "avn.a(Ljava/lang/String;)I": // getStringWidth
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call("kestrel/Names", "hide", "(Ljava/lang/String;)Ljava/lang/String;");
                    super.visitVarInsn(Opcodes.ASTORE, 1);
                    break;
                case "bpx.c(Lbpj;)V": // play
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call("kestrel/Ears", "hear", "(Ljava/lang/Object;)V");
                    break;
                case "ave.a(Lbmj;)V": // loadLogo
                    leave("kestrel/Start", "draws", "()Z");
                    break;
                case "ave.a(Lbdb;Ljava/lang/String;)V": // connect
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call(HOOKS, "world", "(Ljava/lang/Object;)V");
                    break;
                case "auo.d(Laul;)V": // removeTeam
                case "auo.k(Lauk;)V": // removeObjective
                    // Servers remove what isn't there, and the game fails at it over and over.
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    leave(HOOKS, "missing", "(Ljava/lang/Object;)Z");
                    break;
                case "auo.a(Ljava/lang/String;Laul;)V": // removePlayerFromTeam
                    for (int i = 0; i <= 2; i++) {
                        super.visitVarInsn(Opcodes.ALOAD, i);
                    }
                    leave(HOOKS, "stranger", "(Ljava/lang/Object;Ljava/lang/String;Ljava/lang/Object;)Z");
                    break;
                case "bcy.a(Lhd;)V": // onResourcePackSend
                    super.visitVarInsn(Opcodes.ALOAD, 0);
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    leave(HOOKS, "snoops", "(Ljava/lang/Object;Ljava/lang/Object;)Z");
                    break;
                case "bjf.a(Luz;DDDFLboq;)I": // method_10221, which places the item
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    for (int i = 2; i <= 6; i += 2) {
                        super.visitVarInsn(Opcodes.DLOAD, i);
                    }
                    super.visitVarInsn(Opcodes.FLOAD, 8);
                    super.visitVarInsn(Opcodes.ALOAD, 9);
                    call(MARKS, "drop", "(Ljava/lang/Object;DDDFLjava/lang/Object;)I");
                    super.visitInsn(Opcodes.DUP);
                    Label own = new Label();
                    super.visitJumpInsn(Opcodes.IFLT, own);
                    super.visitInsn(Opcodes.IRETURN);
                    super.visitLabel(own);
                    super.visitFrame(Opcodes.F_SAME1, 0, null, 1, new Object[] {Opcodes.INTEGER});
                    super.visitInsn(Opcodes.POP);
                    break;
                case "avi.a(I)V": // setProgressPercentage
                    super.visitVarInsn(Opcodes.ALOAD, 0);
                    super.visitVarInsn(Opcodes.ILOAD, 1);
                    leave(HOOKS, "progress", "(Ljava/lang/Object;I)Z");
                    break;
                case "biv.a(Lpk;DDDF)V": // EntityRenderer.renderFire
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    super.visitVarInsn(Opcodes.DLOAD, 2);
                    super.visitVarInsn(Opcodes.DLOAD, 4);
                    super.visitVarInsn(Opcodes.DLOAD, 6);
                    leave("burns", "(Ljava/lang/Object;DDD)Z");
                    break;
                case "bjh.a(Lzx;Lpr;Lbgr$b;)V": // renderItem
                    super.visitVarInsn(Opcodes.ALOAD, 2);
                    call(OLD, "holder", "(Ljava/lang/Object;)V");
                    break;
                case "ave.b(Z)V": // handleBlockBreaking
                    super.visitVarInsn(Opcodes.ILOAD, 1);
                    call(OLD, "tick", "(Z)V");
                    break;
                case "bjh.a(Lboq;Lzx;)V": // renderBakedItemModel
                    super.visitVarInsn(Opcodes.ALOAD, 2);
                    call(WORLD, "item", "(Ljava/lang/Object;)V");
                    break;
                case "awh.a(ILauo;Lauk;)V": // PlayerListHud.render
                    super.visitVarInsn(Opcodes.ALOAD, 0);
                    super.visitVarInsn(Opcodes.ALOAD, 3);
                    leave(HOOKS, "players", "(Ljava/lang/Object;Ljava/lang/Object;)Z");
                    break;
                case "awv.a([Ljava/lang/String;)V": // setSuggestions
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call(HOOKS, "suggested", "(Ljava/lang/Object;)V");
                    break;
                case "bfk.a(FI)V": // setupCamera
                    call(EYE, "begin", "()V");
                    break;
                case "bfk.a(IFJ)V": // renderWorld
                    super.visitVarInsn(Opcodes.FLOAD, 2);
                    call(WORLD, "begin", "(F)V");
                    break;
                case "bfk.e(F)V": // bobView
                    super.visitInsn(Opcodes.ICONST_1);
                    call(WORLD, "bob", "(Z)V");
                    break;
                case "bfk.f(F)V": // transformCamera
                    super.visitInsn(Opcodes.ICONST_1);
                    call(PLUGINS, "camera", "(Z)V");
                    super.visitVarInsn(Opcodes.FLOAD, 1);
                    call(WORLD, "place", "(F)V");
                    break;
                case "bfk.a(FJ)V": // render
                    call(PLUGINS, "start", "()V");
                    break;
                case "bfn.e(F)V": // renderUnderwaterOverlay
                    leave("skip", "()Z");
                    break;
                case "bfn.f(F)V": // renderFireOverlay
                    leave("burns", "()Z");
                    super.visitInsn(Opcodes.ICONST_1);
                    call(PLUGINS, "fire", "(Z)V");
                    break;
                case "bfk.o()V": // tickRainSplashing
                    leave(PLUGINS, "dry", "()Z");
                    break;
                case "avo.a(F)V": // InGameHud.render
                    super.visitIntInsn(Opcodes.BIPUSH, Speed.HUD);
                    call(SPEED, "mark", "(I)V");
                    call(PLUGINS, "blur", "()V");
                    leave(HOOKS, "clear", "()Z");
                    break;
                case "avo.a(Lauk;Lavr;)V": // renderScoreboardObjective
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    leave(PLUGINS, "board", "(Ljava/lang/Object;)Z");
                    break;
                case "avo.a(Lavr;F)V": // renderHotbar
                    piece(0);
                    break;
                case "avo.d(Lavr;)V": // renderStatusBars
                case "avo.b(Lavr;I)V": // renderExperienceBar
                case "avo.a(Lavr;I)V": // renderHorseHealth
                case "avo.a(Lavr;)V": // renderHeldItemName
                    piece(1);
                    break;
                case "avt.a(I)V": // ChatHud.render
                    piece(2);
                    break;
                case "avo.j()V": // renderBossBar
                    piece(4);
                    break;
                case "avv.a(Lavr;)V": // DebugHud.render
                    super.visitVarInsn(Opcodes.ALOAD, 0);
                    leave(PLUGINS, "debug", "(Ljava/lang/Object;)Z");
                    break;
                case "avt.a()V": // ChatHud.clear
                    call(PLUGINS, "cleared", "()V");
                    break;
                case "avt.a(Leu;I)V": // addMessage: text = Plugins.message(text, id), and nothing without one
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    super.visitVarInsn(Opcodes.ILOAD, 2);
                    call(PLUGINS, "message", "(Ljava/lang/Object;I)Ljava/lang/Object;");
                    super.visitTypeInsn(Opcodes.CHECKCAST, "eu");
                    super.visitVarInsn(Opcodes.ASTORE, 1);
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    Label some = new Label();
                    super.visitJumpInsn(Opcodes.IFNONNULL, some);
                    super.visitInsn(Opcodes.RETURN);
                    super.visitLabel(some);
                    super.visitFrame(Opcodes.F_SAME, 0, null, 0, null);
                    super.visitInsn(Opcodes.NOP);
                    break;
                case "awh.a(IIILbdc;)V": // renderLatencyIcon
                    for (int i = 1; i <= 3; i++) {
                        super.visitVarInsn(Opcodes.ILOAD, i);
                    }
                    super.visitVarInsn(Opcodes.ALOAD, 4);
                    leave(PLUGINS, "ping", "(IIILjava/lang/Object;)Z");
                    break;
                case "bec.a(IDDDDDD[I)Lbeb;": // addParticle, by kind
                    super.visitVarInsn(Opcodes.ILOAD, 1);
                    call(SHOWN, "kind", "(I)V");
                    break;
                case "bec.a(Lbeb;)V": // addParticle
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    leave(SHOWN, "take", "(Ljava/lang/Object;)Z");
                    break;
                case "bec.a(Lpk;Lcy;)V": // addEmitter
                    for (int i = 0; i <= 2; i++) {
                        super.visitVarInsn(Opcodes.ALOAD, i);
                    }
                    leave(PLUGINS, "sparks", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Z");
                    break;
                case "bda.a(Lwn;Lpk;)V": // attackEntity
                    super.visitVarInsn(Opcodes.ALOAD, 2);
                    call(PLUGINS, "hit", "(Ljava/lang/Object;)V");
                    break;
                case "bda.a(Lcj;Lcq;)Z": // breakBlock
                    call(PLUGINS, "mine", "()V");
                    break;
                case "avb.a(I)V": // onKeyPressed
                    super.visitVarInsn(Opcodes.ILOAD, 0);
                    call(PLUGINS, "click", "(I)V");
                    break;
                case "bfn.a(F)V": // renderArmHoldingItem
                    super.visitVarInsn(Opcodes.ALOAD, 0);
                    super.visitVarInsn(Opcodes.FLOAD, 1);
                    call(WORLD, "arm", "(Ljava/lang/Object;F)V");
                    super.visitVarInsn(Opcodes.FLOAD, 1);
                    call(PLUGINS, "arm", "(F)V");
                    leave("handless", "()Z");
                    break;
                case "bjh.a(Lzx;Lboq;Lbgr$b;)V": // renderItem, where a bow that is drawn has another shape
                    super.visitVarInsn(Opcodes.ALOAD, 2);
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call(WARES, "model", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;");
                    super.visitTypeInsn(Opcodes.CHECKCAST, "boq");
                    super.visitVarInsn(Opcodes.ASTORE, 2);
                    break;
                case "bkn.a(Lpr;Lbbo;FFFFFFF)V": // renderGlint
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    super.visitVarInsn(Opcodes.ALOAD, 2);
                    for (int i = 3; i <= 9; i++) {
                        if (i != 5) { // The part of the tick isn't for the model.
                            super.visitVarInsn(Opcodes.FLOAD, i);
                        }
                    }
                    leave(WARES, "shines", "(Ljava/lang/Object;Ljava/lang/Object;FFFFFF)Z");
                    super.visitInsn(Opcodes.ICONST_1);
                    call(WORLD, "glint", "(Z)V");
                    break;
                case "bfk.c(F)V": // renderWeather
                    leave("rained", "()Z");
                    break;
                case "bhi.a(Lalu;DDDFI)V": // PistonBlockEntityRenderer.render
                case "bix.a(Luy;DDDFF)V": // FallingBlockEntityRenderer.render
                case "bfk.a(Lbfr;FI)V": // renderClouds
                case "bfr.a(Lbfx;Lbfd;Lpk;F)V": // drawBlockDamage
                    leave("skip", "()Z");
                    break;
                case "bfr.a(FI)V": // renderSky
                    leave("skyless", "()Z");
                    break;
                case "bjk.a(Luv;DDDFF)V": // LightningEntityRenderer.render
                    leave("struck", "()Z");
                    break;
                case "avo.a(FLavr;)V": // renderVignetteOverlay
                    leave("bare", "()Z");
                    break;
                case "bmi.j()V": // Sprite.update
                    leave("still", "()Z");
                    break;
                case "bfr.a(Lpk;DLbia;IZ)V": // setupTerrain
                    super.visitVarInsn(Opcodes.ALOAD, 0);
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    super.visitVarInsn(Opcodes.DLOAD, 2);
                    super.visitVarInsn(Opcodes.ALOAD, 4);
                    super.visitVarInsn(Opcodes.ILOAD, 6);
                    leave("kestrel/Terrain", "setup", "(Ljava/lang/Object;Ljava/lang/Object;DLjava/lang/Object;Z)Z");
                    break;
                case "bfr.a(Ladf;)V": // renderLayer
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    leave("layer", "(Ljava/lang/Object;)Z");
                    break;
                case "bfr.a(Ladf;DILpk;)I": // renderLayer
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    call(WORLD, "layers", "(Ljava/lang/Object;)Z");
                    Label on = new Label();
                    super.visitJumpInsn(Opcodes.IFEQ, on);
                    super.visitInsn(Opcodes.ICONST_0);
                    super.visitInsn(Opcodes.IRETURN);
                    super.visitLabel(on);
                    super.visitFrame(Opcodes.F_SAME, 0, null, 0, null);
                    super.visitInsn(Opcodes.NOP);
                    break;
                case "bfr.b(IIIIII)V": // updateBlock
                    for (int i = 1; i <= 6; i++) {
                        super.visitVarInsn(Opcodes.ILOAD, i);
                    }
                    call(WORLD, "changed", "(IIIIII)V");
                    break;
                case "bcz.d(II)Lamy;": // getChunk
                    held();
                    place();
                    call(NEAR, "find", "(" + HELD + "II)Ljava/lang/Object;");
                    super.visitInsn(Opcodes.DUP);
                    Label search = new Label();
                    super.visitJumpInsn(Opcodes.IFNULL, search);
                    super.visitTypeInsn(Opcodes.CHECKCAST, "amy");
                    super.visitInsn(Opcodes.ARETURN);
                    super.visitLabel(search);
                    super.visitFrame(Opcodes.F_SAME1, 0, null, 1, new Object[] {"java/lang/Object"});
                    super.visitInsn(Opcodes.POP);
                    break;
                case "bho.a(Ladf;Lbfd;Lbht;Lbhq;)Lcom/google/common/util/concurrent/ListenableFuture;": // upload
                    for (int i = 1; i <= 3; i++) {
                        super.visitVarInsn(Opcodes.ALOAD, i);
                    }
                    call(WORLD, "mesh", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V");
                    break;
                case "bho.a(Lbfd;ILbht;)V": // uploadGlList
                case "bho.a(Lbfd;Lbmt;)V": // uploadVertexBuffer
                    super.visitVarInsn(Opcodes.ALOAD, 1);
                    leave(WORLD, "had", "(Ljava/lang/Object;)Z");
                    break;
                default:
                    break;
            }
        }

        @Override
        public void visitLdcInsn(Object value) {
            // Names of the steps that the game times while it draws the world.
            if (id.equals("bfk.a(IFJ)V")) {
                Integer part = STEPS.get(value);
                if (part != null) {
                    super.visitIntInsn(Opcodes.BIPUSH, part);
                    call(SPEED, "mark", "(I)V");
                }
                if ("camera".equals(value)) {
                    call(WORLD, "clear", "()V");
                } else if ("litParticles".equals(value)) {
                    super.visitVarInsn(Opcodes.FLOAD, 2);
                    call(PLUGINS, "lines", "(F)V");
                } else if ("frustum".equals(value)) {
                    call(WORLD, "camera", "()V");
                } else if ("prepareterrain".equals(value)) {
                    call(EYE, "leave", "()V");
                } else if ("terrain".equals(value)) {
                    call(BETWEEN, "terrain", "()V");
                } else if ("hand".equals(value)) {
                    super.visitVarInsn(Opcodes.FLOAD, 2);
                    call(WORLD, "keep", "(F)V");
                }
            }
            if (id.equals("bfr.a(Lpk;Lbia;F)V")) { // renderEntities
                if ("entities".equals(value)) {
                    call(CROWD, "begin", "()V");
                }
            }
            super.visitLdcInsn(value);
            for (Object[] each : NUMBERS) {
                if (id.equals(each[0]) && each[1].equals(value)) {
                    call(TINTS, (String) each[2], "(I)I");
                }
            }
            if (id.equals("bjh.a(Lboq;)V") && Integer.valueOf(-8372020).equals(value)) { // renderGlint
                call(MARKS, "shine", "(I)I");
            }
            if (id.equals("bfk.d(F)V") && Float.valueOf(14).equals(value)) { // bobViewWhenHurt
                call(PLUGINS, "tilt", "(F)F");
            } else if (id.startsWith("bbj.a(FFFFFF") && Float.valueOf(-0.5235988f).equals(value)) { // setAngles
                call(OLD, "arm", "(F)F");
            } else if (id.equals("biv.a(Lpk;Ljava/lang/String;DDDI)V") && Float.valueOf(1.6f).equals(value)) {
                call(PLUGINS, "name", "(F)F"); // renderLabelIfPresent
            } else if (id.equals("biv.a(Lpk;Ljava/lang/String;DDDI)V") && Float.valueOf(0.25f).equals(value)) {
                call(EXTRAS, "plate", "(F)F");
            } else if (id.equals("bjl.a(Lpr;FFFFFF)V") && Float.valueOf(0.15f).equals(value)) { // renderModel
                super.visitVarInsn(Opcodes.ALOAD, 1);
                call(EXTRAS, "faint", "(FLjava/lang/Object;)F");
            }
        }

        @Override
        public void visitFieldInsn(int code, String owner, String name, String type) {
            // updateFog has its color now, and only darkens it from here on.
            if (id.equals("bfk.i(F)V") && code == Opcodes.GETFIELD && name.equals("T") && !once) {
                once = true;
                super.visitVarInsn(Opcodes.ALOAD, 0);
                call(TINTS, "under", "(Ljava/lang/Object;)V");
            }
            super.visitFieldInsn(code, owner, name, type);
            if (code == Opcodes.GETFIELD && owner.equals("arn") && name.equals("L")
                    && (id.startsWith("bmc.a(") || id.startsWith("ym.a("))) { // The color of a dye
                call(TINTS, "banner", "(I)I");
            }
            // renderEntities goes through the visible sections.
            if (id.equals("bfr.a(Lpk;Lbia;F)V") && code == Opcodes.GETFIELD && name.equals("m")) {
                call("kestrel/Terrain", "busy", "(Ljava/util/List;)Ljava/util/List;");
            }
            // renderLayer sorts what the player came closer to, and then collects the sections with water and glass.
            if (id.equals("bfr.a(Ladf;DILpk;)I") && code == Opcodes.GETFIELD && name.equals("m")) {
                if (once) {
                    call("kestrel/Terrain", "glass", "(Ljava/util/List;)Ljava/util/List;");
                }
                once = true;
            }
            // The render distance where terrain is kept, searched and ticked. Fog and lens keep the player's.
            if (code == Opcodes.GETFIELD && owner.equals("avh") && name.equals("c") && (id.equals("bdb.q()I")
                    || id.equals("bfr.a()V") || id.equals("bfr.a(Lpk;DLbia;IZ)V"))) {
                call("kestrel/Terrain", "distance", "(I)I");
            }
            // getRotationVector: a player looks where the mouse points now, not where it did at the last tick.
            if (id.equals("pr.d(F)Laui;") && code == Opcodes.GETFIELD && (name.equals("aK") || name.equals("aL"))) {
                super.visitVarInsn(Opcodes.ALOAD, 0);
                super.visitInsn(name.equals("aL") ? Opcodes.ICONST_1 : Opcodes.ICONST_0);
                call(PLUGINS, "eyes", "(FLjava/lang/Object;Z)F");
            }
            // updateLightmap reads the brightness setting.
            if (id.equals("bfk.g(F)V") && code == Opcodes.GETFIELD && owner.equals("avh") && name.equals("aJ")) {
                call(PLUGINS, "gamma", "(F)F");
            }
        }

        @Override
        public void visitIntInsn(int code, int value) {
            super.visitIntInsn(code, value);
            // How many messages the chat keeps.
            if (id.equals("avt.a(Leu;IIZ)V") && code == Opcodes.BIPUSH && value == 100) {
                call(PLUGINS, "history", "(I)I");
            }
            if (id.equals("bha.a(Laku;)Ljy;") && code == Opcodes.SIPUSH && value == 256) { // getTexture
                made[0]++; // Banners with other patterns than the first 256 weren't drawn.
                super.visitInsn(Opcodes.POP);
                super.visitIntInsn(code, 4096);
            }
            if (id.equals("ave.j()I") && code == Opcodes.BIPUSH && value == 30) { // getMaxFramerate
                call(HOOKS, "rate", "(I)I");
            }
        }

        @Override
        public void visitMethodInsn(int code, String owner, String name, String type, boolean shared) {
            String to = owner + "." + name + type;
            if (id.startsWith("avn.") && LETTERS.contains(id)) {
                switch (to) {
                    case "bmj.a(Ljy;)V": // bindTexture
                        call(LETTER, "bind", "(Ljava/lang/Object;Ljava/lang/Object;)V");
                        return;
                    case "org/lwjgl/opengl/GL11.glBegin(I)V":
                        call(LETTER, "begin", type);
                        return;
                    case "org/lwjgl/opengl/GL11.glTexCoord2f(FF)V":
                        call(LETTER, "on", type);
                        return;
                    case "org/lwjgl/opengl/GL11.glVertex3f(FFF)V":
                        call(LETTER, "at", type);
                        return;
                    case "org/lwjgl/opengl/GL11.glEnd()V":
                        made[0]++;
                        return;
                    case "bfx.a()Lbfx;": // The lines under and through letters
                        call(LETTER, "end", "()V");
                        break;
                    default:
                }
            }
            for (String[] swap : SWAPS) {
                if (id.equals(swap[0]) && to.equals(swap[1])) {
                    call(FIXES, swap[2], swap[3]);
                    return;
                }
            }
            for (String[] paint : PAINTS) {
                if (id.equals(paint[0]) && to.equals(paint[1])) {
                    if (!paint[6].isEmpty()) {
                        super.visitVarInsn(Opcodes.ALOAD, Integer.parseInt(paint[6]));
                    }
                    String[] types = paint[3].split("=");
                    call(paint[5], paint[2], types[0]);
                    if (types.length > 1) {
                        super.visitTypeInsn(Opcodes.CHECKCAST, types[1]);
                    }
                    return;
                }
            }
            if (STEERS.containsKey(to) && CAMERA.contains(id)) {
                call(EYE, STEERS.get(to), type);
                return;
            }
            if (id.startsWith("auz.") || id.startsWith("bib.")) { // Camera and Frustum ask OpenGL
                if (to.equals("bfl.a(ILjava/nio/FloatBuffer;)V") || to.equals("org/lwjgl/opengl/GL11.glGetInteger(ILjava/nio/IntBuffer;)V")) {
                    call(EYE, name.equals("a") ? "get" : "window", type);
                    return;
                }
            }
            if (id.startsWith("bct.") && to.equals("org/lwjgl/opengl/GL11.glNewList(II)V")) { // compileList
                call(BETWEEN, "list", type);
                return;
            }
            if (id.equals("bfk.g(F)V") && to.equals("blz.d()V")) { // updateLightmap: upload
                super.visitVarInsn(Opcodes.ALOAD, 0);
                super.visitVarInsn(Opcodes.FLOAD, 1);
                call(TINTS, "light", "(Ljava/lang/Object;F)V");
            }
            if (name.equals("a") && type.equals("(Lpk;FFFFFF)V") && SHAPES.contains(id.substring(0, 3))
                    && code == Opcodes.INVOKEVIRTUAL) { // EntityModel.render
                call(FACES, "model", "(Ljava/lang/Object;Ljava/lang/Object;FFFFFF)V");
                return;
            }
            if (id.equals("bcy.a(Lhw;)V") && to.equals("bew.a(Leu;)V")) { // onUpdateSign: sendMessage
                made[0]++; // A sign that is gone already is nothing to tell the player.
                super.visitInsn(Opcodes.POP2);
                return;
            }
            if (id.equals("bcy.a(Lfp;)V") && to.equals("bdc.a()Lcom/mojang/authlib/GameProfile;")) { // onPlayerSpawn
                super.visitVarInsn(Opcodes.ALOAD, 1);
                call(FIXES, "profile", "(Ljava/lang/Object;Ljava/lang/Object;)Lcom/mojang/authlib/GameProfile;");
                return;
            }
            if (id.equals("ave.am()V") && to.equals("bqs.a()V")) { // initializeGame: GLX.createContext
                super.visitMethodInsn(code, owner, name, type, shared);
                call("kestrel/Start", "begin", "()V");
                return;
            }
            if (to.equals("java/lang/System.gc()V") && (id.equals("ave.a(Lbdb;Ljava/lang/String;)V") // connect
                    || id.equals("ave.a(Ljava/lang/String;Ljava/lang/String;Ladp;)V"))) {
                made[0]++; // Java cleans up by itself. This only stops the game for a moment.
                return;
            }
            if (id.equals("ave.a(Ljava/lang/String;Ljava/lang/String;Ladp;)V") && to.equals("java/lang/Thread.sleep(J)V")) {
                call(HOOKS, "nap", type); // startIntegratedServer
                return;
            }
            if (id.startsWith("ave.") && owner.equals("org/lwjgl/opengl/Display")
                    && (name.equals("update") || name.equals("setFullscreen"))) {
                call(HOOKS, name, type);
                return;
            }
            if (id.equals("bmh.b(Lbni;)V") && to.equals("bmf.c()V")) { // TextureStitcher.stitch
                super.visitVarInsn(Opcodes.ALOAD, 0);
                super.visitVarInsn(Opcodes.ALOAD, 1);
                call("kestrel/Connect", "stitch", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V");
                return;
            }
            if (id.equals("pr.bi()V") && to.equals("adm.a(Lcy;DDDDDD[I)V")) { // tickStatusEffects: addParticle
                super.visitVarInsn(Opcodes.ALOAD, 0);
                call(EXTRAS, "swirl", "(Ljava/lang/Object;Ljava/lang/Object;DDDDDD[ILjava/lang/Object;)V");
                return;
            }
            if (id.equals("biv.a(Lpk;Ljava/lang/String;DDDI)V") && to.equals("avn.a(Ljava/lang/String;III)I")) {
                call(EXTRAS, "label", "(Ljava/lang/Object;Ljava/lang/String;III)I"); // renderLabelIfPresent: draw
                return;
            }
            if (id.equals("avf.b()V") && to.equals("org/lwjgl/input/Mouse.setCursorPosition(II)V")) { // grabMouse
                call(EXTRAS, "cursor", type);
                return;
            }
            if (id.startsWith("ave.") && to.equals("org/lwjgl/opengl/Display.sync(I)V")) {
                call(SPEED, "sync", type);
                return;
            }
            if (id.startsWith("ave.") && to.equals("wm.d(I)V")) { // tick: scrollInHotbar
                call(PLUGINS, "wheel", "(Ljava/lang/Object;I)V");
                return;
            }
            if (id.equals("ave.ax()V") && to.equals("bda.m()Z")) { // doUse: isBreakingBlock
                call(OLD, "digging", "(Ljava/lang/Object;)Z");
                return;
            }
            if (id.equals("bjh.a(Lzx;Lboq;Lbgr$b;)V") && to.equals("bgr.a(Lbgr$b;)V")) { // ModelTransformation.apply
                super.visitVarInsn(Opcodes.ALOAD, 1);
                super.visitVarInsn(Opcodes.ALOAD, 2);
                call(OLD, "pose", "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V");
                return;
            }
            if (id.equals("bfk.o()V") && owner.equals("bdb") && type.equals("(Lcy;DDDDDD[I)V")) { // addParticle
                call(WORLD, "splash", "(Ljava/lang/Object;Ljava/lang/Object;DDDDDD[I)V");
                return;
            }
            if (id.equals("bfk.b(FI)V") && to.equals("org/lwjgl/util/glu/Project.gluPerspective(FFFF)V")) { // renderHand
                call(WORLD, "lens", type);
                return;
            }
            if (id.equals("bfk.a(FJ)V") && to.equals("bew.c(FF)V")) { // increaseTransforms
                call(PLUGINS, "turn", "(Ljava/lang/Object;FF)V");
                return;
            }
            if (id.equals("bfk.a(FJ)V") && to.equals("axu.a(IIF)V")) { // Screen.render
                call(HOOKS, "render", "(Ljava/lang/Object;IIF)V");
                return;
            }
            if (id.equals("ave.s()V") && to.equals("axu.p()V")) { // tick: Screen.handleInput
                call(HOOKS, "handle", "(Ljava/lang/Object;)V");
                return;
            }
            if (id.equals("bfr.a(Lwn;Lauh;IF)V")) { // drawBlockOutline
                if (to.equals("bfl.c(FFFF)V")) {
                    call(PLUGINS, "outline", type);
                    return;
                }
                if (to.equals("org/lwjgl/opengl/GL11.glLineWidth(F)V")) {
                    call(PLUGINS, "line", type);
                    return;
                }
            }
            if (id.equals("bct.a(F)V") && to.equals("bfl.o(I)V")) { // ModelPart.render: callList
                super.visitVarInsn(Opcodes.ALOAD, 0);
                call("kestrel/Layers", "part", "(ILjava/lang/Object;)V");
                return;
            }
            if (to.equals("bfl.b(II)V") && Arrays.asList(EYES).contains(id.substring(0, 3))) { // blendFunc
                call(WORLD, "eyes", type);
                return;
            }
            if (id.startsWith("bld.a(") && to.equals("bfl.b(II)V")) { // SlimeFeatureRenderer: blendFunc
                call(WORLD, "shell", type);
                return;
            }
            if (id.startsWith("bkz.a(") && to.equals("bfl.e(I)V")) { // render: cullFace
                call(WORLD, "mushrooms", type);
                return;
            }
            if (id.equals("bkn.a(Lpr;Lbbo;FFFFFFF)V") && to.equals("bfl.c(FFFF)V")) { // renderGlint: color
                call(MARKS, "armor", type);
                return;
            }
            if (id.equals("bfr.a(Lwn;Lauh;IF)V") && to.equals("bfr.a(Laug;)V")) { // drawBlockOutline: drawBox
                call(MARKS, "box", "(Ljava/lang/Object;)V");
                return;
            }
            if (id.equals("bkn.a(Lpr;FFFFFFFI)V") && to.equals("bfl.c(FFFF)V")) { // renderFeature: color
                call(WORLD, "armor", type);
                return;
            }
            if (id.equals("avt.a(I)V") && name.equals("a") && type.equals("(IIIII)V")) { // fill, in ChatHud.render
                call(PLUGINS, "behind", type);
                return;
            }
            if (id.equals("bfn.a(F)V") && to.equals("bfn.b(FF)V")) { // applyEquipAndSwingOffset
                call(OLD, "swing", "(F)F");
            } else if (id.equals("bjl.a(Lpr;FZ)Z") // The color over things that were hit
                    && to.equals("org/lwjgl/opengl/GL11.glTexEnv(IILjava/nio/FloatBuffer;)V")) {
                super.visitVarInsn(Opcodes.ALOAD, 1);
                call(PLUGINS, "hurt", "(Ljava/nio/FloatBuffer;Ljava/lang/Object;)Ljava/nio/FloatBuffer;");
            }
            super.visitMethodInsn(code, owner, name, type, shared);
            if (id.equals("bjh.a(Lzx;Lboq;)V") && to.equals("bjh.a(Lboq;Lzx;)V")) { // renderItem
                super.visitVarInsn(Opcodes.ALOAD, 2);
                call(WARES, "glow", "(Ljava/lang/Object;)V");
            }
            if (id.equals("bnm$a.a()V") && to.equals("bnk.a()Ljava/awt/image/BufferedImage;")) { // loadIcon: getIcon
                call(FIXES, "icon", "(Ljava/awt/image/BufferedImage;)Ljava/awt/image/BufferedImage;");
            }
            if (id.equals("bjl.a(Lpr;FFFFFF)V") && to.equals("pr.ax()Z")) { // renderModel: isInvisible
                super.visitVarInsn(Opcodes.ALOAD, 1);
                call(EXTRAS, "unseen", "(ZLjava/lang/Object;)Z");
            }
            if (id.equals("bkn.a(Lpr;FFFFFFFI)V") && to.equals("yj.x_()Lyj$a;")) { // getMaterial
                super.visitInsn(Opcodes.DUP);
                call(WORLD, "worn", "(Ljava/lang/Object;)V");
            }
            if (id.equals("avo.a(Lauk;Lavr;)V") && to.equals("java/lang/StringBuilder.toString()Ljava/lang/String;")) {
                call(PLUGINS, "points", "(Ljava/lang/String;)Ljava/lang/String;");
            }
        }

        @Override
        public void visitInsn(int code) {
            // runGameLoop, which has one lock. Fixes.none and Fixes.next only lock for a moment.
            if (id.equals("ave.av()V") && (code == Opcodes.MONITORENTER || code == Opcodes.MONITOREXIT)) {
                made[0] += code == Opcodes.MONITORENTER ? 1 : 0;
                super.visitInsn(Opcodes.POP);
                return;
            }
            if (code == Opcodes.ARETURN && id.equals("bec.a(IDDDDDD[I)Lbeb;")) { // addParticle
                super.visitInsn(Opcodes.DUP);
                super.visitVarInsn(Opcodes.ILOAD, 1);
                call(TINTS, "particle", "(Ljava/lang/Object;I)V");
            }
            if (code == Opcodes.RETURN && id.equals("avn.a(Ljava/lang/String;Z)V")) { // renderStringAtPos
                call(LETTER, "end", "()V");
            }
            if (code == Opcodes.RETURN && id.equals("bdn.t_()V")) { // BlockLeakParticle.tick
                super.visitVarInsn(Opcodes.ALOAD, 0);
                call(TINTS, "drip", "(Ljava/lang/Object;)V");
            }
            if (code == Opcodes.FRETURN && id.equals("bfk.a(FZ)F")) { // getFov
                super.visitVarInsn(Opcodes.ILOAD, 2);
                call(WORLD, "fov", "(FZ)F");
            }
            if (code == Opcodes.FRETURN && id.equals("bpx.a(Lbpj;Lbpw;Lbpg;)F")) { // method_7100, the volume
                super.visitVarInsn(Opcodes.ALOAD, 1);
                call("kestrel/Ears", "loud", "(FLjava/lang/Object;)F");
            }
            if (code == Opcodes.FRETURN && id.equals("bet.o()F")) { // getSpeed, which only widens the view
                call(PLUGINS, "steady", "(F)F");
            }
            if (code == Opcodes.ARETURN && id.startsWith("bdc.")) { // PlayerListEntry: its skin, cape and model
                String kind = id.equals("bdc.g()Ljy;") ? "skin" : id.equals("bdc.h()Ljy;") ? "cape"
                        : id.equals("bdc.f()Ljava/lang/String;") ? "model" : null;
                if (kind != null) {
                    super.visitVarInsn(Opcodes.ALOAD, 0);
                    call("kestrel/Names", kind, "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;");
                    super.visitTypeInsn(Opcodes.CHECKCAST, kind.equals("model") ? "java/lang/String" : "jy");
                }
            }
            if (code == Opcodes.IRETURN && id.equals("biu.a(Lpk;Lbia;DDD)Z")) { // shouldRender
                super.visitVarInsn(Opcodes.ALOAD, 1);
                for (int i = 3; i <= 7; i += 2) {
                    super.visitVarInsn(Opcodes.DLOAD, i);
                }
                call("kestrel/Sight", "draws", "(ZLjava/lang/Object;DDD)Z");
            }
            if (code == Opcodes.ARETURN && id.equals("bfo.a(Lzx;)Lboq;")) { // ItemModels.getModel
                super.visitVarInsn(Opcodes.ALOAD, 1);
                call(WARES, "model", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;");
                super.visitTypeInsn(Opcodes.CHECKCAST, "boq");
            }
            if (code == Opcodes.IRETURN && id.equals("biu.a(Lpk;DDDFFZ)Z")) { // render
                call(FACES, "end", "(Z)Z");
            }
            if (code == Opcodes.RETURN && id.equals("bhc.a(Lakw;DDDFI)V")) { // renderEntity
                super.visitVarInsn(Opcodes.ALOAD, 0);
                super.visitVarInsn(Opcodes.ALOAD, 1);
                for (int i = 2; i <= 6; i += 2) {
                    super.visitVarInsn(Opcodes.DLOAD, i);
                }
                super.visitVarInsn(Opcodes.FLOAD, 8);
                super.visitVarInsn(Opcodes.ILOAD, 9);
                call(FACES, "blocked", "(Ljava/lang/Object;Ljava/lang/Object;DDDFI)V");
            }
            if (code == Opcodes.IRETURN && id.equals("avo.b()Z")) { // showCrosshair
                call(PLUGINS, "crosshair", "(Z)Z");
            }
            if (code == Opcodes.IRETURN && id.equals("bjl.a(Lpr;)Z")) { // hasLabel
                super.visitVarInsn(Opcodes.ALOAD, 1);
                call(PLUGINS, "named", "(ZLjava/lang/Object;)Z");
            }
            if (code == Opcodes.ARETURN && id.equals("bgd.a(Lalz;Ladq;Lcj;)Lboq;")) { // getModel
                for (int i = 1; i <= 3; i++) {
                    super.visitVarInsn(Opcodes.ALOAD, i);
                }
                call("kestrel/Connect", "model",
                        "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;");
                super.visitTypeInsn(Opcodes.CHECKCAST, "boq");
            }
            if (code == Opcodes.ARETURN && id.equals("bcz.d(II)Lamy;")) { // getChunk
                super.visitVarInsn(Opcodes.ASTORE, 9);
                super.visitVarInsn(Opcodes.ALOAD, 0);
                held();
                super.visitVarInsn(Opcodes.ALOAD, 9);
                place();
                call(NEAR, "keep", "(" + HELD + "Ljava/lang/Object;II)" + HELD);
                super.visitFieldInsn(Opcodes.PUTFIELD, CHUNKS, "kestrel", HELD);
                super.visitVarInsn(Opcodes.ALOAD, 9);
            }
            if (code == Opcodes.ARETURN && id.equals("bcz.c(II)Lamy;") // getOrGenerateChunk
                    || code == Opcodes.RETURN && id.equals("bcz.b(II)V")) { // unloadChunk
                held();
                place();
                call(NEAR, "forget", "(" + HELD + "II)V");
            }
            if (code == Opcodes.RETURN && id.equals("bkf.a(Lvj;DDDFF)V")) { // TntEntityRenderer.render
                super.visitVarInsn(Opcodes.ALOAD, 0);
                super.visitVarInsn(Opcodes.ALOAD, 1);
                for (int i = 2; i <= 6; i += 2) {
                    super.visitVarInsn(Opcodes.DLOAD, i);
                }
                call(MARKS, "fuse", "(Ljava/lang/Object;Ljava/lang/Object;DDD)V");
            }
            if (code == Opcodes.RETURN) {
                switch (id) {
                    case "bfk.a(FI)V": // setupCamera
                        call(EYE, "end", "()V");
                        break;
                    case "bfk.a(IFJ)V": // renderWorld
                        call(WORLD, "finish", "()V");
                        break;
                    case "ave.n()V": // closeScreen
                        super.visitMethodInsn(Opcodes.INVOKESTATIC, HOOKS, "held", "()V", false);
                        break;
                    case "bfk.e(F)V": // bobView
                        super.visitInsn(Opcodes.ICONST_0);
                        call(WORLD, "bob", "(Z)V");
                        break;
                    case "bfk.a(FJ)V": // render
                        call(HOOKS, "frame", "()V");
                        break;
                    case "bfk.f(F)V": // transformCamera
                        super.visitInsn(Opcodes.ICONST_0);
                        call(PLUGINS, "camera", "(Z)V");
                        break;
                    case "bbr.a(Lpk;FFFFFF)V": // render
                    case "bbr.a()V": // renderRightArm
                    case "bbr.b()V": // renderLeftArm
                        call("kestrel/Layers", "end", "()V");
                        break;
                    case "bbj.a(FFFFFFLpk;)V": // BiPedModel.setAngles
                        super.visitVarInsn(Opcodes.ALOAD, 0);
                        super.visitVarInsn(Opcodes.ALOAD, 7);
                        super.visitVarInsn(Opcodes.FLOAD, 3);
                        super.visitVarInsn(Opcodes.FLOAD, 5);
                        call("kestrel/Limbs", "pose", "(Ljava/lang/Object;Ljava/lang/Object;FF)V");
                        break;
                    case "avf.a()V": // lockMouse
                        call(PLUGINS, "grabbed", "()V");
                        break;
                    case "avf.c()V": // updateMouse
                        super.visitVarInsn(Opcodes.ALOAD, 0);
                        call(PLUGINS, "mouse", "(Ljava/lang/Object;)V");
                        break;
                    case "bfn.f(F)V": // renderFireOverlay
                        super.visitInsn(Opcodes.ICONST_0);
                        call(PLUGINS, "fire", "(Z)V");
                        break;
                    case "avo.a(F)V": // InGameHud.render
                        call(HOOKS, "hud", "()V");
                        break;
                    case "avo.a(Lauk;Lavr;)V": // The parts of the HUD
                    case "avo.a(Lavr;F)V":
                    case "avo.d(Lavr;)V":
                    case "avo.b(Lavr;I)V":
                    case "avo.a(Lavr;I)V":
                    case "avo.a(Lavr;)V":
                    case "avt.a(I)V":
                    case "avo.j()V":
                        super.visitMethodInsn(Opcodes.INVOKESTATIC, PLUGINS, "placed", "()V", false);
                        break;
                    case "bkn.a(Lpr;Lbbo;FFFFFFF)V": // renderGlint
                        super.visitInsn(Opcodes.ICONST_0);
                        call(WORLD, "glint", "(Z)V");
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
