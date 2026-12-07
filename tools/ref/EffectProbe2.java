import org.joml.Matrix4f;

public final class EffectProbe2 {
    private static void show(String label, Matrix4f m) {
        System.out.println(label
                + " m00=" + hex(m.m00()) + " m01=" + hex(m.m01())
                + " m10=" + hex(m.m10()) + " m11=" + hex(m.m11())
                + " m30=" + hex(m.m30()) + " m31=" + hex(m.m31()));
    }

    private static String hex(float v) {
        return Integer.toHexString(Float.floatToIntBits(v));
    }

    public static void main(String[] args) {
        Matrix4f v = new Matrix4f().identity();
        float b = -0.0f;
        float bob = 0.0f;
        float tx = (float) Math.sin(b * Math.PI) * bob * 0.5f;
        float ty = -(float) Math.abs(Math.cos(b * Math.PI) * bob);
        v.translate(tx, ty, 0.0f);
        show("translate", v);
        float roll = (float) Math.toRadians((float) Math.sin(b * Math.PI) * bob * 3.0f);
        System.out.println("roll=" + hex(roll));
        v.rotate(roll, 0, 0, 1);
        show("rotate", v);

        Matrix4f z = new Matrix4f().identity().translate(tx, ty, 0.0f);
        z.rotateZ(roll);
        show("rotateZ", z);

        Matrix4f t = new Matrix4f().identity().translate(tx, ty, 0.0f);
        t.rotateTowardsXY((float) Math.sin(roll), (float) Math.cos(roll));
        show("rotateTowards", t);
    }
}
