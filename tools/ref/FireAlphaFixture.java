import javax.imageio.ImageIO;
import javax.imageio.ImageReader;
import javax.imageio.metadata.IIOMetadata;
import javax.imageio.stream.ImageInputStream;
import java.awt.image.BufferedImage;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

import org.w3c.dom.NamedNodeMap;
import org.w3c.dom.Node;

/**
 * Fixture independiente que reproduce exactamente el decodificado de GIF y la
 * síntesis de alfa de OdeugFireAtlasSupport, sin necesitar contexto OpenGL.
 */
public final class FireAlphaFixture {
    private static final int FRAME_COUNT = 12;
    private static final int FRAME_SIZE = 64;

    private record GifFrameInfo(int left, int top, int width, int height, String disposalMethod) {
    }

    public static void main(String[] args) throws Exception {
        Path gifPath = Path.of(args[0]);
        Path output = Path.of(args[1]);
        List<BufferedImage> fireFrames = loadGifFrames(gifPath, FRAME_COUNT, FRAME_SIZE);
        BufferedImage strip = new BufferedImage(FRAME_COUNT * FRAME_SIZE, FRAME_SIZE, BufferedImage.TYPE_INT_ARGB);
        for (int i = 0; i < FRAME_COUNT; i++) {
            BufferedImage frame = ensureArgb(fireFrames.get(Math.min(i, fireFrames.size() - 1)), FRAME_SIZE);
            if (!hasTransparentPixels(frame)) {
                applySyntheticAlphaKey(frame);
            }
            BufferedImage scaled = scaleImageNearest(frame, FRAME_SIZE, FRAME_SIZE);
            for (int y = 0; y < FRAME_SIZE; y++) {
                for (int x = 0; x < FRAME_SIZE; x++) {
                    strip.setRGB(i * FRAME_SIZE + x, y, scaled.getRGB(x, y));
                }
            }
            int transparent = 0;
            int semi = 0;
            int opaque = 0;
            for (int y = 0; y < FRAME_SIZE; y++) {
                for (int x = 0; x < FRAME_SIZE; x++) {
                    int a = (scaled.getRGB(x, y) >>> 24) & 0xFF;
                    if (a == 0) {
                        transparent++;
                    } else if (a < 250) {
                        semi++;
                    } else {
                        opaque++;
                    }
                }
            }
            System.out.println("frame " + i + ": zero=" + transparent + " semi=" + semi + " opaque=" + opaque);
        }
        ImageIO.write(strip, "png", output.toFile());
    }

    private static List<BufferedImage> loadGifFrames(Path gifPath, int frameCount, int frameSize) throws Exception {
        List<BufferedImage> frames = new ArrayList<>();
        if (gifPath == null || !Files.exists(gifPath)) {
            return frames;
        }
        try (ImageInputStream stream = ImageIO.createImageInputStream(gifPath.toFile())) {
            Iterator<ImageReader> readers = ImageIO.getImageReaders(stream);
            if (!readers.hasNext()) {
                return frames;
            }
            ImageReader reader = readers.next();
            try {
                reader.setInput(stream, false, false);
                int availableFrames = Math.max(1, reader.getNumImages(true));
                List<BufferedImage> decodedFrames = decodeGifFrames(reader, availableFrames, frameSize);
                for (int i = 0; i < frameCount; i++) {
                    int frameIndex = frameCount <= 1
                            ? 0
                            : Math.round(i * (decodedFrames.size() - 1) / (float) (frameCount - 1));
                    frames.add(ensureArgb(decodedFrames.get(frameIndex), frameSize));
                }
            } finally {
                reader.dispose();
            }
        }
        return frames;
    }

    private static List<BufferedImage> decodeGifFrames(ImageReader reader, int frameCount, int frameSize) throws Exception {
        List<BufferedImage> decodedFrames = new ArrayList<>(frameCount);
        BufferedImage firstFrame = ensureArgb(reader.read(0), frameSize);
        int[] logicalSize = readGifLogicalScreenSize(reader);
        GifFrameInfo firstInfo = readGifFrameInfo(reader.getImageMetadata(0), firstFrame);
        int canvasWidth = Math.max(Math.max(1, logicalSize[0]), firstInfo.left() + firstInfo.width());
        int canvasHeight = Math.max(Math.max(1, logicalSize[1]), firstInfo.top() + firstInfo.height());
        int[] canvasPixels = new int[canvasWidth * canvasHeight];

        for (int frameIndex = 0; frameIndex < frameCount; frameIndex++) {
            BufferedImage rawFrame = frameIndex == 0 ? firstFrame : ensureArgb(reader.read(frameIndex), frameSize);
            GifFrameInfo frameInfo = readGifFrameInfo(reader.getImageMetadata(frameIndex), rawFrame);
            int[] restorePreviousPixels = "restoreToPrevious".equals(frameInfo.disposalMethod()) ? canvasPixels.clone() : null;
            compositeGifFrameOntoCanvas(rawFrame, frameInfo, canvasPixels, canvasWidth, canvasHeight);
            decodedFrames.add(bufferedImageFromPixels(canvasPixels, canvasWidth, canvasHeight));
            applyGifDisposal(frameInfo, canvasPixels, canvasWidth, canvasHeight, restorePreviousPixels);
        }
        return decodedFrames;
    }

    private static int[] readGifLogicalScreenSize(ImageReader reader) throws Exception {
        IIOMetadata metadata = reader.getStreamMetadata();
        if (metadata == null) {
            return new int[]{0, 0};
        }
        Node root = metadata.getAsTree("javax_imageio_gif_stream_1.0");
        Node logicalScreenDescriptor = findMetadataNode(root, "LogicalScreenDescriptor");
        int width = readMetadataInt(logicalScreenDescriptor, "logicalScreenWidth", 0);
        int height = readMetadataInt(logicalScreenDescriptor, "logicalScreenHeight", 0);
        return new int[]{width, height};
    }

    private static GifFrameInfo readGifFrameInfo(IIOMetadata metadata, BufferedImage fallbackImage) throws Exception {
        int left = 0;
        int top = 0;
        int width = fallbackImage == null ? 1 : Math.max(1, fallbackImage.getWidth());
        int height = fallbackImage == null ? 1 : Math.max(1, fallbackImage.getHeight());
        String disposalMethod = "none";

        if (metadata != null) {
            Node root = metadata.getAsTree("javax_imageio_gif_image_1.0");
            Node imageDescriptor = findMetadataNode(root, "ImageDescriptor");
            left = readMetadataInt(imageDescriptor, "imageLeftPosition", 0);
            top = readMetadataInt(imageDescriptor, "imageTopPosition", 0);
            width = Math.max(width, readMetadataInt(imageDescriptor, "imageWidth", width));
            height = Math.max(height, readMetadataInt(imageDescriptor, "imageHeight", height));

            Node graphicControlExtension = findMetadataNode(root, "GraphicControlExtension");
            String metadataDisposal = readMetadataString(graphicControlExtension, "disposalMethod", disposalMethod);
            if (metadataDisposal != null && !metadataDisposal.isBlank()) {
                disposalMethod = metadataDisposal;
            }
        }

        return new GifFrameInfo(left, top, width, height, disposalMethod);
    }

    private static Node findMetadataNode(Node root, String nodeName) {
        if (root == null) {
            return null;
        }
        if (nodeName.equals(root.getNodeName())) {
            return root;
        }
        Node child = root.getFirstChild();
        while (child != null) {
            Node match = findMetadataNode(child, nodeName);
            if (match != null) {
                return match;
            }
            child = child.getNextSibling();
        }
        return null;
    }

    private static int readMetadataInt(Node node, String attributeName, int fallback) {
        String value = readMetadataString(node, attributeName, null);
        if (value == null || value.isBlank()) {
            return fallback;
        }
        try {
            return Integer.parseInt(value.trim());
        } catch (NumberFormatException ignored) {
            return fallback;
        }
    }

    private static String readMetadataString(Node node, String attributeName, String fallback) {
        if (node == null) {
            return fallback;
        }
        NamedNodeMap attributes = node.getAttributes();
        if (attributes == null) {
            return fallback;
        }
        Node attribute = attributes.getNamedItem(attributeName);
        return attribute == null ? fallback : attribute.getNodeValue();
    }

    private static void compositeGifFrameOntoCanvas(BufferedImage frame,
                                                    GifFrameInfo frameInfo,
                                                    int[] canvasPixels,
                                                    int canvasWidth,
                                                    int canvasHeight) {
        int frameWidth = Math.max(1, frame.getWidth());
        int frameHeight = Math.max(1, frame.getHeight());
        int[] framePixels = frame.getRGB(0, 0, frameWidth, frameHeight, null, 0, frameWidth);
        for (int y = 0; y < frameHeight; y++) {
            int dstY = frameInfo.top() + y;
            if (dstY < 0 || dstY >= canvasHeight) {
                continue;
            }
            for (int x = 0; x < frameWidth; x++) {
                int dstX = frameInfo.left() + x;
                if (dstX < 0 || dstX >= canvasWidth) {
                    continue;
                }
                int srcArgb = framePixels[y * frameWidth + x];
                int srcAlpha = (srcArgb >>> 24) & 0xFF;
                if (srcAlpha == 0) {
                    continue;
                }
                int dstIndex = dstY * canvasWidth + dstX;
                canvasPixels[dstIndex] = blendArgb(srcArgb, canvasPixels[dstIndex]);
            }
        }
    }

    private static void applyGifDisposal(GifFrameInfo frameInfo,
                                         int[] canvasPixels,
                                         int canvasWidth,
                                         int canvasHeight,
                                         int[] restorePreviousPixels) {
        if ("restoreToBackgroundColor".equals(frameInfo.disposalMethod())) {
            int clearWidth = Math.max(1, frameInfo.width());
            int clearHeight = Math.max(1, frameInfo.height());
            for (int y = 0; y < clearHeight; y++) {
                int dstY = frameInfo.top() + y;
                if (dstY < 0 || dstY >= canvasHeight) {
                    continue;
                }
                int rowStart = dstY * canvasWidth;
                for (int x = 0; x < clearWidth; x++) {
                    int dstX = frameInfo.left() + x;
                    if (dstX < 0 || dstX >= canvasWidth) {
                        continue;
                    }
                    canvasPixels[rowStart + dstX] = 0;
                }
            }
        } else if ("restoreToPrevious".equals(frameInfo.disposalMethod()) && restorePreviousPixels != null) {
            System.arraycopy(restorePreviousPixels, 0, canvasPixels, 0, canvasPixels.length);
        }
    }

    private static BufferedImage bufferedImageFromPixels(int[] pixels, int width, int height) {
        BufferedImage image = new BufferedImage(width, height, BufferedImage.TYPE_INT_ARGB);
        image.setRGB(0, 0, width, height, pixels, 0, width);
        return image;
    }

    private static int blendArgb(int srcArgb, int dstArgb) {
        int srcA = (srcArgb >>> 24) & 0xFF;
        if (srcA >= 255) {
            return srcArgb;
        }
        int dstA = (dstArgb >>> 24) & 0xFF;
        if (dstA == 0) {
            return srcArgb;
        }

        float srcAlpha = srcA / 255.0f;
        float dstAlpha = dstA / 255.0f;
        float outAlpha = srcAlpha + dstAlpha * (1.0f - srcAlpha);
        if (outAlpha <= 0.0f) {
            return 0;
        }

        int srcR = (srcArgb >> 16) & 0xFF;
        int srcG = (srcArgb >> 8) & 0xFF;
        int srcB = srcArgb & 0xFF;
        int dstR = (dstArgb >> 16) & 0xFF;
        int dstG = (dstArgb >> 8) & 0xFF;
        int dstB = dstArgb & 0xFF;

        int outR = Math.round(((srcR * srcAlpha) + (dstR * dstAlpha * (1.0f - srcAlpha))) / outAlpha);
        int outG = Math.round(((srcG * srcAlpha) + (dstG * dstAlpha * (1.0f - srcAlpha))) / outAlpha);
        int outB = Math.round(((srcB * srcAlpha) + (dstB * dstAlpha * (1.0f - srcAlpha))) / outAlpha);
        int outA = Math.round(outAlpha * 255.0f);
        return (outA << 24) | (outR << 16) | (outG << 8) | outB;
    }

    private static BufferedImage ensureArgb(BufferedImage image, int frameSize) {
        if (image == null) {
            return new BufferedImage(frameSize, frameSize, BufferedImage.TYPE_INT_ARGB);
        }
        int width = Math.max(1, image.getWidth());
        int height = Math.max(1, image.getHeight());
        BufferedImage converted = new BufferedImage(width, height, BufferedImage.TYPE_INT_ARGB);
        int[] pixels = image.getRGB(0, 0, width, height, null, 0, width);
        converted.setRGB(0, 0, width, height, pixels, 0, width);
        return converted;
    }

    private static boolean hasTransparentPixels(BufferedImage image) {
        if (image == null || !image.getColorModel().hasAlpha()) {
            return false;
        }
        for (int y = 0; y < image.getHeight(); y++) {
            for (int x = 0; x < image.getWidth(); x++) {
                if (((image.getRGB(x, y) >>> 24) & 0xFF) < 250) {
                    return true;
                }
            }
        }
        return false;
    }

    private static void applySyntheticAlphaKey(BufferedImage image) {
        int width = image.getWidth();
        int height = image.getHeight();
        if (width <= 0 || height <= 0) {
            return;
        }

        boolean[] transparentMask = new boolean[width * height];
        int[] queue = new int[width * height];
        int head = 0;
        int tail = 0;

        for (int x = 0; x < width; x++) {
            tail = enqueueFireBackgroundSeed(image, x, 0, width, transparentMask, queue, tail);
            tail = enqueueFireBackgroundSeed(image, x, height - 1, width, transparentMask, queue, tail);
        }
        for (int y = 1; y < height - 1; y++) {
            tail = enqueueFireBackgroundSeed(image, 0, y, width, transparentMask, queue, tail);
            tail = enqueueFireBackgroundSeed(image, width - 1, y, width, transparentMask, queue, tail);
        }

        while (head < tail) {
            int index = queue[head++];
            int x = index % width;
            int y = index / width;

            if (x > 0) {
                tail = enqueueFireBackgroundFill(image, x - 1, y, width, transparentMask, queue, tail);
            }
            if (x + 1 < width) {
                tail = enqueueFireBackgroundFill(image, x + 1, y, width, transparentMask, queue, tail);
            }
            if (y > 0) {
                tail = enqueueFireBackgroundFill(image, x, y - 1, width, transparentMask, queue, tail);
            }
            if (y + 1 < height) {
                tail = enqueueFireBackgroundFill(image, x, y + 1, width, transparentMask, queue, tail);
            }
        }

        for (int y = 0; y < height; y++) {
            for (int x = 0; x < width; x++) {
                int index = y * width + x;
                int argb = image.getRGB(x, y);
                int alpha = (argb >>> 24) & 0xFF;
                int r = (argb >> 16) & 0xFF;
                int g = (argb >> 8) & 0xFF;
                int b = argb & 0xFF;

                if (transparentMask[index]) {
                    image.setRGB(x, y, argb & 0x00FFFFFF);
                    continue;
                }

                int softenedAlpha = softenFireEdgeAlpha(r, g, b, alpha);
                if (softenedAlpha != alpha) {
                    image.setRGB(x, y, (softenedAlpha << 24) | (r << 16) | (g << 8) | b);
                }
            }
        }
    }

    private static int enqueueFireBackgroundSeed(BufferedImage image,
                                                 int x,
                                                 int y,
                                                 int width,
                                                 boolean[] transparentMask,
                                                 int[] queue,
                                                 int tail) {
        int argb = image.getRGB(x, y);
        int r = (argb >> 16) & 0xFF;
        int g = (argb >> 8) & 0xFF;
        int b = argb & 0xFF;
        if (!isFireBackgroundSeed(r, g, b)) {
            return tail;
        }
        return enqueueFireBackgroundPixel(x, y, width, transparentMask, queue, tail);
    }

    private static int enqueueFireBackgroundFill(BufferedImage image,
                                                 int x,
                                                 int y,
                                                 int width,
                                                 boolean[] transparentMask,
                                                 int[] queue,
                                                 int tail) {
        int argb = image.getRGB(x, y);
        int r = (argb >> 16) & 0xFF;
        int g = (argb >> 8) & 0xFF;
        int b = argb & 0xFF;
        if (!isFireBackgroundFillCandidate(r, g, b)) {
            return tail;
        }
        return enqueueFireBackgroundPixel(x, y, width, transparentMask, queue, tail);
    }

    private static int enqueueFireBackgroundPixel(int x,
                                                  int y,
                                                  int width,
                                                  boolean[] transparentMask,
                                                  int[] queue,
                                                  int tail) {
        int index = y * width + x;
        if (transparentMask[index]) {
            return tail;
        }
        transparentMask[index] = true;
        queue[tail++] = index;
        return tail;
    }

    private static boolean isFireBackgroundSeed(int r, int g, int b) {
        int max = Math.max(r, Math.max(g, b));
        int sum = r + g + b;
        return max <= 18 || sum <= 24;
    }

    private static boolean isFireBackgroundFillCandidate(int r, int g, int b) {
        int max = Math.max(r, Math.max(g, b));
        int sum = r + g + b;
        return max <= 34 || sum <= 48;
    }

    private static int softenFireEdgeAlpha(int r, int g, int b, int alpha) {
        int max = Math.max(r, Math.max(g, b));
        int sum = r + g + b;
        if (max <= 26 || sum <= 40) {
            return 0;
        }
        if (max <= 52 || sum <= 82) {
            float t = Math.max(0.0f, Math.min(1.0f, (max - 26.0f) / 26.0f));
            return Math.max(0, Math.min(255, Math.round(alpha * t)));
        }
        return alpha;
    }

    private static BufferedImage scaleImageNearest(BufferedImage source, int targetWidth, int targetHeight) {
        BufferedImage scaled = new BufferedImage(targetWidth, targetHeight, BufferedImage.TYPE_INT_ARGB);
        int sourceWidth = Math.max(1, source.getWidth());
        int sourceHeight = Math.max(1, source.getHeight());
        for (int y = 0; y < targetHeight; y++) {
            int srcY = Math.min(sourceHeight - 1, (int) ((y / (double) targetHeight) * sourceHeight));
            for (int x = 0; x < targetWidth; x++) {
                int srcX = Math.min(sourceWidth - 1, (int) ((x / (double) targetWidth) * sourceWidth));
                scaled.setRGB(x, y, source.getRGB(srcX, srcY));
            }
        }
        return scaled;
    }
}
