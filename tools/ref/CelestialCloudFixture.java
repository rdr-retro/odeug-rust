import org.joml.Vector3f;
import sun.misc.Unsafe;
import time.TimeConfig;
import time.TimeSystem;
import world.clouds.CloudManager;
import world.utils.FloatArrayBuilder;

import java.lang.reflect.Field;
import java.lang.reflect.Method;

/**
 * Genera fixtures para la geometria pura de CelestialRenderer y CloudManager.
 *
 * Los orbitales, alfas y quads usan las mismas operaciones float/JOML que el
 * juego. Para CloudManager se invocan por reflexion los metodos privados
 * `isCloudCell`, `noise` y `addTintedQuad` sin ejecutar el constructor, que
 * requiere un contexto OpenGL.
 */
public final class CelestialCloudFixture {
    private static final StringBuilder OUT = new StringBuilder();
    private static final float DISTANCE = 140.0f;
    private static final float SUN_SIZE = 26.0f;
    private static final float MOON_SIZE = 22.0f;
    private static final float ECLIPSE_SIZE = 28.0f;
    private static final float TILT = 20.0f;

    private static final Unsafe UNSAFE = loadUnsafe();

    public static void main(String[] args) throws Exception {
        CelestialRenderer celestial = new CelestialRenderer(
                DISTANCE, SUN_SIZE, MOON_SIZE, ECLIPSE_SIZE, TILT
        );

        emitOrbits(celestial);
        emitAlphas();
        emitCelestialQuads();
        emitCloudNoise();
        emitCloudFlat();
        emitCloudExtruded();

        System.out.print(OUT);
    }

    private static void emitOrbits(CelestialRenderer celestial) {
        float[] angles = {
                -180.0f, -90.0f, -45.0f, -20.0f, 0.0f, 15.0f, 45.0f,
                90.0f, 135.0f, 180.0f, 225.0f, 270.0f, 315.0f, 360.0f
        };
        for (float angle : angles) {
            Vector3f offset = celestial.getCelestialOrbitOffset(angle, DISTANCE);
            Vector3f direction = new Vector3f(
                    celestial.getCelestialOrbitOffset(angle, 1.0f)
            ).normalize();
            emit("{"
                    + "\"kind\":\"orbit\","
                    + "\"angleBits\":" + bits(angle) + ","
                    + "\"offset\":" + bits(offset) + ","
                    + "\"direction\":" + bits(direction)
                    + "}");
        }
    }

    private static void emitAlphas() {
        TimeSystem defaultTime = new TimeSystem(42L, TimeConfig.defaults());
        TimeConfig eclipseConfig = new TimeConfig(
                24_000L, 1_000L, 1_000L, true, 1.0d,
                900L, 120L, 0, 0, 6_000L, 500L
        );
        TimeSystem eclipseTime = new TimeSystem(42L, eclipseConfig);
        long[] times = {
                0L, 2_000L, 5_550L, 6_000L, 6_450L, 12_000L, 12_500L,
                18_000L, 23_999L
        };

        for (long time : times) {
            defaultTime.setTime(time);
            eclipseTime.setTime(time);
            emitAlpha("default", defaultTime);
            emitAlpha("eclipse", eclipseTime);
        }
    }

    private static void emitAlpha(String series, TimeSystem timeSystem) {
        float daylight = clamp(timeSystem.getDaylightStrength(), 0.0f, 1.0f);
        float eclipse = clamp(timeSystem.getEclipseStrength(), 0.0f, 1.0f);
        float sun = clamp(
                Math.max(0.22f, daylight) * (1.0f - eclipse * 0.12f),
                0.0f,
                1.0f
        );
        float moon = clamp(1.0f - daylight * 0.85f, 0.0f, 1.0f);
        emit("{"
                + "\"kind\":\"alpha\","
                + "\"series\":\"" + series + "\","
                + "\"time\":" + timeSystem.getTime() + ","
                + "\"daylightBits\":" + bits(timeSystem.getDaylightStrength()) + ","
                + "\"eclipseBits\":" + bits(timeSystem.getEclipseStrength()) + ","
                + "\"sunBits\":" + bits(sun) + ","
                + "\"moonBits\":" + bits(moon)
                + "}");
    }

    private static void emitCelestialQuads() {
        Vector3f right = new Vector3f(0.8660254f, 0.0f, -0.5f).normalize();
        Vector3f up = new Vector3f(0.0f, 1.0f, 0.0f);
        Vector3f center = new Vector3f(12.5f, -70.25f, 133.75f);
        emitCelestialQuad("sun", center, right, up, SUN_SIZE, 0.7345f);
        emitCelestialQuad("moon", center, right, up, MOON_SIZE, 0.15f);
        emitCelestialQuad("eclipse", center, right, up, ECLIPSE_SIZE, 0.421f);

        Vector3f tiltedRight = new Vector3f(-0.5f, 0.25f, 0.8291562f).normalize();
        Vector3f tiltedUp = new Vector3f(0.1f, 0.9682458f, -0.22941573f).normalize();
        emitCelestialQuad("tilted-sun", center, tiltedRight, tiltedUp, SUN_SIZE, 0.98001f);
    }

    private static void emitCelestialQuad(
            String name,
            Vector3f center,
            Vector3f right,
            Vector3f up,
            float size,
            float alpha
    ) {
        float halfSize = size * 0.5f;
        Vector3f rightOffset = new Vector3f(right).mul(halfSize);
        Vector3f upOffset = new Vector3f(up).mul(halfSize);
        Vector3f p0 = new Vector3f(center).sub(rightOffset).sub(upOffset);
        Vector3f p1 = new Vector3f(center).add(rightOffset).sub(upOffset);
        Vector3f p2 = new Vector3f(center).add(rightOffset).add(upOffset);
        Vector3f p3 = new Vector3f(center).sub(rightOffset).add(upOffset);

        FloatArrayBuilder builder = new FloatArrayBuilder(60);
        addTexturedQuad3D(builder, p0, p1, p2, p3, 1.0f, alpha);
        emit("{"
                + "\"kind\":\"celestialQuad\","
                + "\"name\":\"" + name + "\","
                + "\"center\":" + bits(center) + ","
                + "\"right\":" + bits(right) + ","
                + "\"up\":" + bits(up) + ","
                + "\"sizeBits\":" + bits(size) + ","
                + "\"alphaBits\":" + bits(alpha) + ","
                + "\"vertices\":" + bits(builder)
                + "}");
    }

    private static void addTexturedQuad3D(
            FloatArrayBuilder builder,
            Vector3f p0,
            Vector3f p1,
            Vector3f p2,
            Vector3f p3,
            float alpha,
            float colorAlpha
    ) {
        builder.add(p0.x, p0.y, p0.z, 1.0f, 1.0f, 1.0f, colorAlpha, 0.0f, 1.0f, 0.0f);
        builder.add(p1.x, p1.y, p1.z, 1.0f, 1.0f, 1.0f, colorAlpha, 1.0f, 1.0f, 0.0f);
        builder.add(p2.x, p2.y, p2.z, 1.0f, 1.0f, 1.0f, colorAlpha, 1.0f, 0.0f, 0.0f);
        builder.add(p0.x, p0.y, p0.z, 1.0f, 1.0f, 1.0f, colorAlpha, 0.0f, 1.0f, 0.0f);
        builder.add(p2.x, p2.y, p2.z, 1.0f, 1.0f, 1.0f, colorAlpha, 1.0f, 0.0f, 0.0f);
        builder.add(p3.x, p3.y, p3.z, 1.0f, 1.0f, 1.0f, colorAlpha, 0.0f, 0.0f, 0.0f);
    }

    private static void emitCloudNoise() throws Exception {
        CloudManager clouds = unsafeCloudManager();
        Method isCloudCell = CloudManager.class.getDeclaredMethod(
                "isCloudCell", int.class, int.class
        );
        Method noise = CloudManager.class.getDeclaredMethod(
                "noise", double.class, double.class
        );
        isCloudCell.setAccessible(true);
        noise.setAccessible(true);

        int[] cells = {
                -40, -21, -20, -5, -1, 0, 1, 2, 5, 9, 20, 21, 40, 117
        };
        for (int cellX : cells) {
            for (int cellZ : cells) {
                boolean cloud = (boolean) isCloudCell.invoke(clouds, cellX, cellZ);
                double value = (double) noise.invoke(
                        clouds, cellX * 0.4, cellZ * 0.4
                );
                emit("{"
                        + "\"kind\":\"cloudCell\","
                        + "\"cellX\":" + cellX + ","
                        + "\"cellZ\":" + cellZ + ","
                        + "\"noiseBits\":" + Double.doubleToLongBits(value) + ","
                        + "\"cloud\":" + (cloud ? 1 : 0)
                        + "}");
            }
        }
    }

    private static void emitCloudFlat() {
        float[] cameras = {0.0f, 8.3f, -127.75f};
        float[] tint = {0.91f, 0.95f, 0.99f};
        float rain = 0.35f;
        float size = 2048.0f;
        float px = cameras[0];
        float pz = cameras[2];
        float alpha = 0.78f + rain * 0.08f;

        FloatArrayBuilder builder = new FloatArrayBuilder(64);
        builder.add(px - size, 128.0f, pz - size, tint[0], tint[1], tint[2], alpha, 0, 0, 0.0f);
        builder.add(px + size, 128.0f, pz - size, tint[0], tint[1], tint[2], alpha, 1, 0, 0.0f);
        builder.add(px + size, 128.0f, pz + size, tint[0], tint[1], tint[2], alpha, 1, 1, 0.0f);
        builder.add(px - size, 128.0f, pz - size, tint[0], tint[1], tint[2], alpha, 0, 0, 0.0f);
        builder.add(px + size, 128.0f, pz + size, tint[0], tint[1], tint[2], alpha, 1, 1, 0.0f);
        builder.add(px - size, 128.0f, pz + size, tint[0], tint[1], tint[2], alpha, 0, 1, 0.0f);

        emit("{"
                + "\"kind\":\"cloudFlat\","
                + "\"camera\":" + bits(cameras) + ","
                + "\"tint\":" + bits(tint) + ","
                + "\"rainBits\":" + bits(rain) + ","
                + "\"vertices\":" + bits(builder)
                + "}");
    }

    private static void emitCloudExtruded() throws Exception {
        CloudManager clouds = unsafeCloudManager();
        setCloudOffset(clouds, 0.1234f);

        Method isCloudCell = CloudManager.class.getDeclaredMethod(
                "isCloudCell", int.class, int.class
        );
        Method addTintedQuad = CloudManager.class.getDeclaredMethod(
                "addTintedQuad",
                FloatArrayBuilder.class,
                float.class, float.class, float.class,
                float.class, float.class, float.class,
                float.class, float.class, float.class,
                float.class, float.class, float.class,
                float[].class,
                float.class, float.class, float.class,
                float.class
        );
        isCloudCell.setAccessible(true);
        addTintedQuad.setAccessible(true);

        float[] camera = {8.3f, 70.0f, -12.7f};
        float[] tint = {0.91f, 0.95f, 0.99f};
        float rain = 0.35f;
        float cloudOffset = 0.1234f;
        double offsetX = cloudOffset * 2.5;
        double offsetZ = cloudOffset * 1.25;
        int centerCellX = (int) Math.floor(camera[0] / 16.0f + offsetX);
        int centerCellZ = (int) Math.floor(camera[2] / 16.0f + offsetZ);
        FloatArrayBuilder builder = new FloatArrayBuilder(180_000);

        for (int cellZ = centerCellZ - 20; cellZ <= centerCellZ + 20; cellZ++) {
            for (int cellX = centerCellX - 20; cellX <= centerCellX + 20; cellX++) {
                if (!(boolean) isCloudCell.invoke(clouds, cellX, cellZ)) {
                    continue;
                }

                float minX = (float) ((cellX - offsetX) * 16.0f);
                float minZ = (float) ((cellZ - offsetZ) * 16.0f);
                float maxX = minX + 16.0f;
                float maxZ = minZ + 16.0f;
                float minY = 128.0f;
                float maxY = 128.0f + 4.0f;

                addTinted(clouds, builder, addTintedQuad, minX, maxY, minZ, maxX, maxY, minZ, maxX, maxY, maxZ, minX, maxY, maxZ, tint, 1.00f, 1.00f, 1.00f, rain);
                addTinted(clouds, builder, addTintedQuad, minX, minY, maxZ, maxX, minY, maxZ, maxX, minY, minZ, minX, minY, minZ, tint, 0.92f, 0.93f, 0.95f, rain);
                if (!(boolean) isCloudCell.invoke(clouds, cellX, cellZ - 1)) {
                    addTinted(clouds, builder, addTintedQuad, minX, maxY, minZ, minX, minY, minZ, maxX, minY, minZ, maxX, maxY, minZ, tint, 0.96f, 0.97f, 0.98f, rain);
                }
                if (!(boolean) isCloudCell.invoke(clouds, cellX, cellZ + 1)) {
                    addTinted(clouds, builder, addTintedQuad, maxX, maxY, maxZ, maxX, minY, maxZ, minX, minY, maxZ, minX, maxY, maxZ, tint, 0.97f, 0.98f, 0.99f, rain);
                }
                if (!(boolean) isCloudCell.invoke(clouds, cellX - 1, cellZ)) {
                    addTinted(clouds, builder, addTintedQuad, minX, maxY, maxZ, minX, minY, maxZ, minX, minY, minZ, minX, maxY, minZ, tint, 0.96f, 0.97f, 0.99f, rain);
                }
                if (!(boolean) isCloudCell.invoke(clouds, cellX + 1, cellZ)) {
                    addTinted(clouds, builder, addTintedQuad, maxX, maxY, minZ, maxX, minY, minZ, maxX, minY, maxZ, maxX, maxY, maxZ, tint, 0.96f, 0.97f, 0.99f, rain);
                }
            }
        }

        emit("{"
                + "\"kind\":\"cloudExtruded\","
                + "\"camera\":" + bits(camera) + ","
                + "\"tint\":" + bits(tint) + ","
                + "\"rainBits\":" + bits(rain) + ","
                + "\"offsetBits\":" + bits(cloudOffset) + ","
                + "\"vertices\":" + bits(builder)
                + "}");
    }

    private static void addTinted(
            CloudManager clouds,
            FloatArrayBuilder builder,
            Method method,
            float x0, float y0, float z0,
            float x1, float y1, float z1,
            float x2, float y2, float z2,
            float x3, float y3, float z3,
            float[] tint,
            float faceR, float faceG, float faceB,
            float rain
    ) throws Exception {
        method.invoke(
                clouds,
                builder,
                x0, y0, z0, x1, y1, z1, x2, y2, z2, x3, y3, z3,
                tint, faceR, faceG, faceB, rain
        );
    }

    private static CloudManager unsafeCloudManager() throws Exception {
        return (CloudManager) UNSAFE.allocateInstance(CloudManager.class);
    }

    private static void setCloudOffset(CloudManager clouds, float offset) throws Exception {
        Field field = CloudManager.class.getDeclaredField("cloudOffset");
        field.setAccessible(true);
        field.setFloat(clouds, offset);
    }

    private static Unsafe loadUnsafe() {
        try {
            Field field = Unsafe.class.getDeclaredField("theUnsafe");
            field.setAccessible(true);
            return (Unsafe) field.get(null);
        } catch (ReflectiveOperationException error) {
            throw new RuntimeException("No se pudo obtener Unsafe", error);
        }
    }

    private static float clamp(float value, float min, float max) {
        return Math.max(min, Math.min(max, value));
    }

    private static String bits(Vector3f value) {
        return bits(new float[]{value.x, value.y, value.z});
    }

    private static String bits(float[] values) {
        return bits(values, values.length);
    }

    private static String bits(FloatArrayBuilder builder) {
        return bits(builder.array(), builder.size());
    }

    private static String bits(float[] values, int length) {
        StringBuilder out = new StringBuilder("[");
        for (int index = 0; index < length; index++) {
            if (index > 0) {
                out.append(',');
            }
            out.append(Float.floatToIntBits(values[index]));
        }
        return out.append(']').toString();
    }

    private static long bits(float value) {
        return Float.floatToIntBits(value);
    }

    private static void emit(String line) {
        OUT.append(line).append('\n');
    }
}
