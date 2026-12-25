// SPDX-License-Identifier: GPL-3.0-only
package kestrel;

import java.awt.image.BufferedImage;
import java.awt.image.DataBufferByte;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.nio.ByteBuffer;
import java.util.ArrayDeque;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import javax.imageio.IIOImage;
import javax.imageio.ImageIO;
import javax.imageio.ImageWriteParam;
import javax.imageio.ImageWriter;
import net.minecraft.client.MinecraftClient;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL12;

/**
 * Writes pictures of the game into a video: an AVI file with a JPEG for each picture.
 * Every system and video editor can open it, and nothing else has to be installed.
 */
final class Film {
    static final int RATE = 60;
    private static final int THREADS = Math.max(1, Math.min(6, Runtime.getRuntime().availableProcessors() - 2));
    private static final int HEAD = 224;
    /** Many programs can't read more of such a file, so another one follows then. */
    private static final long LARGEST = 1900L << 20;

    private final ExecutorService workers = Executors.newFixedThreadPool(THREADS);
    private final ArrayDeque<Future<byte[]>> coming = new ArrayDeque<Future<byte[]>>();
    private final String name;
    private final File folder;
    final int width;
    final int height;
    private int part;
    private RandomAccessFile to;
    private ByteArrayOutputStream index;
    private int count;
    private int largest;

    Film(File folder, String name, int width, int height) throws IOException {
        this.folder = folder;
        String free = name;
        for (int i = 2; new File(folder, free + ".avi").exists() || new File(folder, free + " part 2.avi").exists(); i++) {
            free = name + " (" + i + ")";
        }
        this.name = free;
        // Some programs only take even sizes.
        this.width = width & ~1;
        this.height = height & ~1;
        try {
            next();
        } catch (IOException problem) {
            workers.shutdown();
            throw problem;
        }
    }

    /** Keep what the game just drew. */
    void add() throws IOException {
        final int w = width;
        final int h = height;
        final ByteBuffer pixels = BufferUtils.createByteBuffer(w * h * 3);
        GL11.glPixelStorei(GL11.GL_PACK_ALIGNMENT, 1);
        GL11.glReadPixels(0, 0, w, h, GL12.GL_BGR, GL11.GL_UNSIGNED_BYTE, pixels);
        GL11.glPixelStorei(GL11.GL_PACK_ALIGNMENT, 4);
        coming.add(workers.submit(new Callable<byte[]>() {
            @Override
            public byte[] call() throws IOException {
                return jpeg(pixels, w, h);
            }
        }));
        while (coming.size() > THREADS * 2) {
            write();
        }
    }

    private static byte[] jpeg(ByteBuffer pixels, int w, int h) throws IOException {
        BufferedImage image = new BufferedImage(w, h, BufferedImage.TYPE_3BYTE_BGR);
        byte[] all = ((DataBufferByte) image.getRaster().getDataBuffer()).getData();
        for (int y = 0; y < h; y++) {
            pixels.position((h - 1 - y) * w * 3);
            pixels.get(all, y * w * 3, w * 3);
        }
        ImageWriter writer = ImageIO.getImageWritersByFormatName("jpeg").next();
        try {
            ImageWriteParam how = writer.getDefaultWriteParam();
            how.setCompressionMode(ImageWriteParam.MODE_EXPLICIT);
            how.setCompressionQuality(0.92f);
            ByteArrayOutputStream out = new ByteArrayOutputStream(w * h / 3);
            writer.setOutput(new javax.imageio.stream.MemoryCacheImageOutputStream(out) {
                @Override
                public void close() throws IOException {
                    flush();
                    super.close();
                }
            });
            writer.write(null, new IIOImage(image, null, null), how);
            ((javax.imageio.stream.ImageOutputStream) writer.getOutput()).close();
            return out.toByteArray();
        } finally {
            writer.dispose();
        }
    }

    private void write() throws IOException {
        byte[] picture;
        try {
            picture = coming.remove().get();
        } catch (InterruptedException problem) {
            throw new IOException(problem);
        } catch (ExecutionException problem) {
            throw new IOException(problem.getCause());
        }
        if (to.getFilePointer() + picture.length + index.size() > LARGEST) {
            close();
            next();
        }
        ByteBuffer entry = small(16).put(word("00dc")).putInt(16);
        entry.putInt((int) to.getFilePointer() - HEAD + 4).putInt(picture.length);
        index.write(entry.array());
        to.write(small(8).put(word("00dc")).putInt(picture.length).array());
        to.write(picture);
        if ((picture.length & 1) != 0) {
            to.write(0);
        }
        count++;
        largest = Math.max(largest, picture.length);
    }

    private void next() throws IOException {
        part++;
        folder.mkdirs();
        to = new RandomAccessFile(new File(folder, name + (part == 1 ? "" : " part " + part) + ".avi"), "rw");
        index = new ByteArrayOutputStream();
        count = 0;
        largest = 0;
        to.write(head(0));
    }

    /** Finish the file. The sizes at its start are only known now. */
    private void close() throws IOException {
        try {
            long end = to.getFilePointer();
            to.write(small(8).put(word("idx1")).putInt(index.size()).array());
            index.writeTo(new java.io.FileOutputStream(to.getFD()));
            to.seek(0);
            to.write(head((int) (end - HEAD)));
        } finally {
            to.close();
        }
    }

    private byte[] head(int movie) {
        ByteBuffer b = small(HEAD);
        b.put(word("RIFF")).putInt(HEAD - 8 + movie + 8 + index.size()).put(word("AVI "));
        b.put(word("LIST")).putInt(4 + 64 + 124).put(word("hdrl"));
        b.put(word("avih")).putInt(56);
        b.putInt(1000000 / RATE).putInt(largest * RATE).putInt(0).putInt(16).putInt(count).putInt(0).putInt(1);
        b.putInt(largest).putInt(width).putInt(height).putInt(0).putInt(0).putInt(0).putInt(0);
        b.put(word("LIST")).putInt(4 + 64 + 48).put(word("strl"));
        b.put(word("strh")).putInt(56).put(word("vids")).put(word("MJPG"));
        b.putInt(0).putInt(0).putInt(0).putInt(1).putInt(RATE).putInt(0).putInt(count).putInt(largest).putInt(-1).putInt(0);
        b.putShort((short) 0).putShort((short) 0).putShort((short) width).putShort((short) height);
        b.put(word("strf")).putInt(40);
        b.putInt(40).putInt(width).putInt(height).putShort((short) 1).putShort((short) 24).put(word("MJPG"));
        b.putInt(width * height * 3).putInt(0).putInt(0).putInt(0).putInt(0);
        b.put(word("LIST")).putInt(4 + movie).put(word("movi"));
        return b.array();
    }

    private static ByteBuffer small(int size) {
        return ByteBuffer.allocate(size).order(java.nio.ByteOrder.LITTLE_ENDIAN);
    }

    private static byte[] word(String four) {
        return four.getBytes(java.nio.charset.StandardCharsets.US_ASCII);
    }

    boolean fits(MinecraftClient client) {
        return (client.width & ~1) == width && (client.height & ~1) == height;
    }

    /** Whatever is there by now can be watched, also after a problem. */
    void end() throws IOException {
        try {
            while (!coming.isEmpty()) {
                write();
            }
        } finally {
            workers.shutdown();
            close();
        }
    }
}
