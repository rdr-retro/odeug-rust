import org.joml.Matrix4f;

public final class EffectProbe {
    private static void show(String label, Matrix4f m) {
        float[] a = new float[16];
        m.get(a);
        StringBuilder out = new StringBuilder(label + ": ");
        for (float v : a) out.append(Integer.toHexString(Float.floatToIntBits(v))).append(' ');
        System.out.println(out);
    }

    public static void main(String[] args) {
        Matrix4f v = new Matrix4f().identity();
        show("identity", v);
        float b = -0.0f;
        float bob = 0.0f;
        float tilt = 0.0f;
        float tx = (float) Math.sin(b * Math.PI) * bob * 0.5f;
        float ty = -(float) Math.abs(Math.cos(b * Math.PI) * bob);
        System.out.println("tx=" + Integer.toHexString(Float.floatToIntBits(tx)) + " ty=" + Integer.toHexString(Float.floatToIntBits(ty)));
        v.translate(tx, ty, 0.0f);
        show("translate", v);
        float roll = (float) Math.toRadians((float) Math.sin(b * Math.PI) * bob * 3.0f);
        System.out.println("roll=" + Integer.toHexString(Float.floatToIntBits(roll)));
        v.rotate(roll, 0, 0, 1);
        show("roll", v);
        float pitch = (float) Math.toRadians((float) Math.abs(Math.cos(b * Math.PI - 0.2f) * bob) * 5.0f);
        v.rotate(pitch, 1, 0, 0);
        show("pitch", v);
        v.rotate((float) Math.toRadians(tilt), 1, 0, 0);
        show("tilt", v);
        v.rotate((float) Math.toRadians(0.0f), 1, 0, 0);
        show("viewPitch", v);
        v.rotate((float) Math.toRadians(-90.0f + 90.0f), 0, 1, 0);
        show("viewYaw", v);
        v.translate(-8.0f, -2.0f, -8.0f);
        show("eye", v);
    }
}
