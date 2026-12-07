import org.joml.Matrix4f;
import org.joml.Vector3f;

/**
 * Genera fixtures de la matriz de cámara que construye Odeug.renderFrame.
 *
 * Reproduce el orden exacto de Java: perspectiva JOML, rotación X de pitch,
 * rotación Y de yaw+90, traslación al ojo y producto projection * view. También
 * serializa las columnas que Java usa como camRight/camUp y la inversa de la VP.
 */
public final class CameraFixture {
    private static final StringBuilder OUT = new StringBuilder();

    public static void main(String[] args) {
        // yaw, pitch, eyeX, eyeY, eyeZ, aspect, fov
        float[][] cases = {
                {-90.0f, 0.0f, 8.0f, 2.0f, 8.0f, 16.0f / 9.0f, 75.0f},
                {-90.0f, 0.0f, 8.0f, 2.0f, 8.0f, 1024.0f / 576.0f, 75.0f},
                {0.0f, 0.0f, -12.25f, 70.5f, 33.75f, 16.0f / 9.0f, 75.0f},
                {45.0f, 32.5f, 0.1f, 64.0f, -0.2f, 4.0f / 3.0f, 75.0f},
                {135.0f, -22.5f, 120.0f, 100.0f, -80.0f, 21.0f / 9.0f, 70.0f},
                {180.0f, 89.0f, 0.0f, 0.0f, 0.0f, 16.0f / 9.0f, 75.0f},
                {-180.0f, -89.0f, -0.0f, -0.0f, -0.0f, 1.0f, 90.0f},
                {270.0f, 12.25f, 1.0f, 2.0f, 3.0f, 16.0f / 10.0f, 60.0f},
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

        Matrix4f projection = new Matrix4f()
                .identity()
                .perspective((float) Math.toRadians(fov), aspect, 0.05f, 1000.0f);
        Matrix4f view = new Matrix4f().identity();
        view.rotate((float) Math.toRadians(pitch), 1.0f, 0.0f, 0.0f);
        view.rotate((float) Math.toRadians(yaw + 90.0f), 0.0f, 1.0f, 0.0f);
        view.translate(-eyeX, -eyeY, -eyeZ);
        Matrix4f viewProjection = new Matrix4f(projection).mul(view);
        Matrix4f inverseViewProjection = new Matrix4f(viewProjection).invert();
        Vector3f right = new Vector3f(view.m00(), view.m10(), view.m20()).normalize();
        Vector3f up = new Vector3f(view.m01(), view.m11(), view.m21()).normalize();

        emit("{"
                + "\"kind\":\"camera\","
                + "\"name\":\"" + yaw + "/" + pitch + "\","
                + "\"yawBits\":" + bits(yaw) + ","
                + "\"pitchBits\":" + bits(pitch) + ","
                + "\"eye\":" + bits(new float[]{eyeX, eyeY, eyeZ}) + ","
                + "\"aspectBits\":" + bits(aspect) + ","
                + "\"fovBits\":" + bits(fov) + ","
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
