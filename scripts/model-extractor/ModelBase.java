import java.util.*;
public class ModelBase {
    public float swingProgress; public boolean isRiding, isChild;
    public int textureWidth=64, textureHeight=32;
    public List<ModelRenderer> boxList=new ArrayList<>();
    private Map<String,int[]> textures=new HashMap<>();
    protected void setTextureOffset(String name,int x,int y){textures.put(name,new int[]{x,y});}
    public int[] getTextureOffset(String name){return textures.getOrDefault(name,new int[]{0,0});}
}
class MathHelper {
    public static float sin(float f){return (float)Math.sin(f);}
    public static float cos(float f){return (float)Math.cos(f);}
    public static float sqrt_float(float f){return (float)Math.sqrt(f);}
    public static float sqrt_double(double f){return (float)Math.sqrt(f);}
}
