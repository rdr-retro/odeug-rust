import org.joml.Matrix4f;
import org.joml.Vector3f;

/**
 * Genera fixtures de la vista de primera persona con `applyCameraEffects`.
 *
 * Reproduce el orden exacto de `Odeug.renderFrame`: identidad, efectos de
 * daño/balanceo/cabeceo, rotación X de pitch, rotación Y de yaw+90, traslación
 * al ojo y producto projection * view. Los valores de los getters se pasan ya
 * interpolados, igual que haría `Player` con `partialTick`.
 */
public final class CameraEffectsFixture {
    private static final StringBuilder OUT = new StringBuilder();

    public static void main(String[] args) {
        // yaw, pitch, eyeX, eyeY, eyeZ, aspect, fov,
        // hurtTime, hurtDir, walkDist, bob, tilt, partialTick
        float[][] cases = {
                {-90.0f, 0.0f, 8.0f, 2.0f, 8.0f, 16.0f / 9.0f, 75.0f,
                        0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.5f},
                {-90.0f, 0.0f, 8.0f, 2.0f, 8.0f, 1024.0f / 576.0f, 75.0f,
                        0.0f, 0.0f, 3.25f, 0.08f, 2.5f, 0.25f},
                {45.0f, 32.5f, 0.1f, 64.0f, -0.2f, 4.0f / 3.0f, 77.25f,
                        10.0f, 0.0f, 12.75f, 0.1f, 0.0f, 0.5f},
                {135.0f, -22.5f, 120.0f, 100.0f, -80.0f, 21.0f / 9.0f, 70.0f,
                        9.0f, 45.0f, 1.5f, 0.04f, -7.5f, 0.75f},
                {-180.0f, 89.0f, 0.0f, 0.0f, 0.0f, 16.0f / 9.0f, 82.5f,
                        10.0f, -90.0f, 0.0f, 0.0f, 12.0f, 0.0f},
                {270.0f, 12.25f, 1.0f, 2.0f, 3.0f, 16.0f / 10.0f, 95.0f,
                        3.0f, 180.0f, -2.5f, 0.1f, -3.0f, 0.33333334f},
        };

        for (float[] values : cases) {
            emitCase(values);
        }
        System.out.print(OUT);
    }

    private static void emitCase(float[] values) {
        float yaw = values[0];
        float pitch = values[1];
        float eyeX = values[2];
        float eyeY = values[3];
        float eyeZ = values[4];
        float aspect = values[5];
        float fov = values[6];
        float hurtTime = values[7];
        float hurtDir = values[8];
        float walkDist = values[9];
        float bob = values[10];
        float tilt = values[11];
        float partialTick = values[12];

        Matrix4f projection = new Matrix4f()
                .identity()
                .perspective((float) Math.toRadians(fov), aspect, 0.05f, 1000.0f);
        Matrix4f view = new Matrix4f().identity();

        float hurt = hurtTime - partialTick;
        if (hurt >= 0.0f) {
            hurt /= 10.0f;
            hurt = (float) Math.sin(hurt * hurt * hurt * hurt * Math.PI);
            float rr = hurtDir;
            view.rotate((float) Math.toRadians(-rr), 0, 1, 0);
            view.rotate((float) Math.toRadians(-hurt * 14.0f), 0, 0, 1);
            view.rotate((float) Math.toRadians(rr), 0, 1, 0);
        }

        float b = -(walkDist);
        view.translate(
                (float) Math.sin(b * Math.PI) * bob * 0.5f,
                -(float) Math.abs(Math.cos(b * Math.PI) * bob),
                0.0f);
        view.rotate((float) Math.toRadians((float) Math.sin(b * Math.PI) * bob * 3.0f), 0, 0, 1);
        view.rotate((float) Math.toRadians((float) Math.abs(Math.cos(b * Math.PI - 0.2f) * bob) * 5.0f), 1, 0, 0);
        view.rotate((float) Math.toRadians(tilt), 1, 0, 0);

        view.rotate((float) Math.toRadians(pitch), 1, 0, 0);
        view.rotate((float) Math.toRadians(yaw + 90.0f), 0, 1, 0);
        view.translate(-eyeX, -eyeY, -eyeZ);
        Matrix4f viewProjection = new Matrix4f(projection).mul(view);
        Matrix4f inverseViewProjection = new Matrix4f(viewProjection).invert();
        Vector3f right = new Vector3f(view.m00(), view.m10(), view.m20()).normalize();
        Vector3f up = new Vector3f(view.m01(), view.m11(), view.m21()).normalize();

        emit("{"
                + "\"kind\":\"cameraEffects\","
                + "\"name\":\"" + yaw + "/" + pitch + "/" + hurtTime + "/" + hurtDir + "\","
                + "\"yawBits\":" + bits(yaw) + ","
                + "\"pitchBits\":" + bits(pitch) + ","
                + "\"eye\":" + bits(new float[]{eyeX, eyeY, eyeZ}) + ","
                + "\"aspectBits\":" + bits(aspect) + ","
                + "\"fovBits\":" + bits(fov) + ","
                + "\"hurtTimeBits\":" + bits(hurtTime) + ","
                + "\"hurtDirBits\":" + bits(hurtDir) + ","
                + "\"walkDistBits\":" + bits(walkDist) + ","
                + "\"bobBits\":" + bits(bob) + ","
                + "\"tiltBits\":" + bits(tilt) + ","
                + "\"partialTickBits\":" + bits(partialTick) + ","
                + "\"projection\":" + bits(projection) + ","
                + "\"view\":" + bits(view) + ","
                + "\"viewProjection\":" + bits(viewProjection) + ","
                + "\"inverseViewProjection\":" + bits(inverseViewProjection) + ","
                + "\"right\":" + bits(right) + ","
                + "\"up\":" + bits(up)
                + "}");
    }

    private static String bits(Matrix4f matrix) {
        float[] values = new float[16];
        matrix.get(values);
        return bits(values);
    }

    private static String bits(Vector3f value) {
        return bits(new float[]{value.x, value.y, value.z});
    }

    private static String bits(float[] values) {
        StringBuilder out = new StringBuilder("[");
        for (int index = 0; index < values.length; index++) {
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
