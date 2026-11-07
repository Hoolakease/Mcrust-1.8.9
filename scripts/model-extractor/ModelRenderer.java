import java.util.*;
public class ModelRenderer {
    public float rotateAngleX,rotateAngleY,rotateAngleZ,rotationPointX,rotationPointY,rotationPointZ;
    public float offsetX,offsetY,offsetZ,textureWidth,textureHeight;
    public boolean mirror,showModel=true,isHidden;
    public String name=""; public ModelRenderer parent;
    public List<ModelRenderer> children=new ArrayList<>();
    public List<float[]> boxes=new ArrayList<>();
    private ModelBase base; private int u,v; private String boxName;
    public ModelRenderer(ModelBase model){this(model,(String)null);}
    public ModelRenderer(ModelBase model,String name){base=model;boxName=name;textureWidth=model.textureWidth;textureHeight=model.textureHeight;model.boxList.add(this);}
    public ModelRenderer(ModelBase model,int u,int v){this(model);setTextureOffset(u,v);}
    public ModelRenderer setTextureOffset(int x,int y){u=x;v=y;return this;}
    public ModelRenderer setTextureSize(int w,int h){textureWidth=w;textureHeight=h;return this;}
    public void setRotationPoint(float x,float y,float z){rotationPointX=x;rotationPointY=y;rotationPointZ=z;}
    public void addChild(ModelRenderer child){child.parent=this;children.add(child);}
    public ModelRenderer addBox(String name,float x,float y,float z,int w,int h,int d){int[] uv=base.getTextureOffset(boxName+"."+name);setTextureOffset(uv[0],uv[1]);return addBox(x,y,z,w,h,d);}
    public ModelRenderer addBox(float x,float y,float z,int w,int h,int d){record(x,y,z,w,h,d,0,mirror);return this;}
    public ModelRenderer addBox(float x,float y,float z,int w,int h,int d,boolean m){record(x,y,z,w,h,d,0,m);return this;}
    public void addBox(float x,float y,float z,int w,int h,int d,float inflate){record(x,y,z,w,h,d,inflate,mirror);}
    private void record(float x,float y,float z,int w,int h,int d,float inflate,boolean m){boxes.add(new float[]{x,y,z,w,h,d,inflate,u,v,m?1:0,textureWidth,textureHeight});}
}
