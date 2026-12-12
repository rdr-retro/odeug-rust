import org.joml.*;
public class Probe {
  public static void main(String[] a){
    Matrix4f v=new Matrix4f().identity();
    v.rotate(0.3f,1,0,0).rotate(0.7f,0,1,0).translate(-8,-2,-8);
    System.out.println("m03="+v.m03()+" m13="+v.m13()+" m23="+v.m23());
    System.out.println("m30="+v.m30()+" m31="+v.m31()+" m32="+v.m32()+" m33="+v.m33());
    float[] arr=new float[16]; v.get(arr);
    System.out.println(java.util.Arrays.toString(arr));
  }
}
