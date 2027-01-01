package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.awt.image.BufferedImage;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.util.Base64;
import java.util.LinkedHashMap;
import java.util.Map;
import javax.imageio.ImageIO;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.entity.model.EntityModel;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.client.texture.NativeImageBackedTexture;
import net.minecraft.util.Identifier;
import org.lwjgl.opengl.GL11;

/** Who is in the bird's place on the main menu, from a model in the format of Sparrow's store. */
final class Pet {
    /** A little smaller than the store's own size, which is the game's. */
    private static final float STEP = 1 / 20f;
    /** The one in use, or null for the bird. */
    static Pet now;
    private static String told = "";

    private final Map<String, ModelPart> parts = new LinkedHashMap<>();
    private final Map<String, float[]> rests = new LinkedHashMap<>();
    private final JsonArray moves;
    private final Identifier texture;

    /** A model, or anything else for none. */
    static void choose(String model) {
        if (model.equals(told)) {
            return;
        }
        told = model;
        if (now != null) {
            // shortcut: its boxes stay on the graphics card until the game ends, until somebody swaps hundreds
            MinecraftClient.getInstance().getTextureManager().close(now.texture);
        }
        now = null;
        if (model.startsWith("{")) {
            try {
                now = new Pet(new JsonParser().parse(model).getAsJsonObject());
            } catch (IOException | RuntimeException problem) {
                Hooks.say("This menu pet can't be drawn. " + problem);
            }
        }
    }

    private Pet(JsonObject model) throws IOException {
        byte[] file = Base64.getDecoder().decode(model.getAsJsonObject("texture").get("png").getAsString());
        BufferedImage picture = ImageIO.read(new ByteArrayInputStream(file));
        EntityModel owner = new EntityModel() {};
        for (JsonElement each : model.getAsJsonArray("parts")) {
            JsonObject one = each.getAsJsonObject();
            ModelPart part = new ModelPart(owner);
            part.setTextureSize(picture.getWidth(), picture.getHeight());
            float[] at = three(one, "pivot");
            float[] turn = three(one, "rotation");
            for (JsonElement box : one.getAsJsonArray("cubes")) {
                JsonObject cube = box.getAsJsonObject();
                float[] from = three(cube, "origin");
                float[] size = three(cube, "size");
                JsonArray uv = cube.getAsJsonArray("uv");
                part.setTextureOffset(uv.get(0).getAsInt(), uv.get(1).getAsInt());
                float more = cube.has("inflate") ? cube.get("inflate").getAsFloat() : 0;
                part.addCuboid(from[0], from[1], from[2], (int) size[0], (int) size[1], (int) size[2], more);
            }
            String name = one.get("name").getAsString();
            parts.put(name, part);
            rests.put(name, new float[] {at[0], at[1], at[2], rad(turn[0]), rad(turn[1]), rad(turn[2])});
        }
        moves = model.has("animations") ? model.getAsJsonArray("animations") : new JsonArray();
        texture = MinecraftClient.getInstance().getTextureManager().registerDynamicTexture("kestrel_pet",
                new NativeImageBackedTexture(picture));
    }

    private static float rad(float degrees) {
        return (float) Math.toRadians(degrees);
    }

    private static float[] three(JsonObject from, String name) {
        float[] out = new float[3];
        for (int i = 0; from.has(name) && i < 3; i++) {
            out[i] = from.getAsJsonArray(name).get(i).getAsFloat();
        }
        return out;
    }

    /** With the head along z and its middle where the game is now. `ticks` move it. */
    void draw(double ticks) {
        Map<String, float[]> poses = new LinkedHashMap<>();
        rests.forEach((name, rest) -> poses.put(name, rest.clone()));
        for (JsonElement each : moves) {
            JsonObject move = each.getAsJsonObject();
            float[] pose = poses.get(move.get("part").getAsString());
            if (pose == null) {
                continue;
            }
            double phase = move.has("phase") ? move.get("phase").getAsDouble() : 0;
            double round = (ticks / move.get("period").getAsDouble() + phase) * 2 * Math.PI;
            int axis = "xyz".indexOf(move.get("axis").getAsString());
            String motion = move.get("motion").getAsString();
            double much = motion.equals("spin") ? round : Math.sin(round) * move.get("amplitude").getAsDouble();
            pose[motion.equals("bob") ? axis : axis + 3] += motion.equals("swing") ? Math.toRadians(much) : much;
        }
        MinecraftClient.getInstance().getTextureManager().bindTexture(texture);
        // The store's models are upside down and look back, as the game's own do.
        GL11.glRotatef(180, 1, 0, 0);
        boolean blends = GL11.glIsEnabled(GL11.GL_BLEND);
        GL11.glEnable(GL11.GL_BLEND);
        GL11.glBlendFunc(GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA);
        parts.forEach((name, part) -> {
            float[] pose = poses.get(name);
            part.setPivot(pose[0], pose[1], pose[2]);
            part.posX = pose[3];
            part.posY = pose[4];
            part.posZ = pose[5];
            part.render(STEP);
        });
        if (!blends) {
            GL11.glDisable(GL11.GL_BLEND);
        }
    }
}
