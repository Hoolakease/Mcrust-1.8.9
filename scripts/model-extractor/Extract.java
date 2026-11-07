import java.lang.reflect.*;
import java.util.*;
public class Extract {
    static String nums(float... values){return Arrays.toString(values);}
    public static void main(String[] names)throws Exception {
        StringJoiner all=new StringJoiner(",","{","}");
        for(String name:names)try {
            Class<?> cls=Class.forName(name.equals("ModelPlayerSlim")?"ModelPlayer":name);Constructor<?>[] ctors=cls.getConstructors();
            Arrays.sort(ctors,Comparator.comparingInt(Constructor::getParameterCount));
            Object instance=null;
            for(Constructor<?> ctor:ctors)try {
                Class<?>[] types=ctor.getParameterTypes();Object[] values=new Object[types.length];
                for(int i=0;i<types.length;i++){
                    if(types[i]==float.class) values[i]=0f;
                    else if(types[i]==int.class) values[i]=name.equals("ModelSlime")?16:name.equals("ModelQuadruped")?12:0;
                    else if(types[i]==boolean.class) values[i]=name.equals("ModelPlayerSlim")||name.equals("ModelEnderCrystal");
                    else throw new IllegalArgumentException("unsupported constructor");
                }
                instance=ctor.newInstance(values);break;
            }catch(Exception ignored){}
            if(instance==null){System.err.println("No usable constructor: "+name);continue;}
            ModelBase model=(ModelBase)instance;
            Set<ModelRenderer> active=Collections.newSetFromMap(new IdentityHashMap<>());
            for(Class<?> c=cls;c!=ModelBase.class;c=c.getSuperclass())for(Field f:c.getDeclaredFields()) {
                f.setAccessible(true);Object value=f.get(instance);
                if(value instanceof ModelRenderer){ModelRenderer r=(ModelRenderer)value;r.name=f.getName();add(active,r);}
                else if(value instanceof ModelRenderer[]){ModelRenderer[] rs=(ModelRenderer[])value;for(int i=0;i<rs.length;i++)if(rs[i]!=null){rs[i].name=f.getName()+"["+i+"]";add(active,rs[i]);}}
            }
            List<ModelRenderer> parts=new ArrayList<>();for(ModelRenderer p:model.boxList)if(active.contains(p))parts.add(p);
            StringJoiner jsonParts=new StringJoiner(",","[","]");
            for(ModelRenderer p:parts){StringJoiner boxes=new StringJoiner(",","[","]");for(float[] b:p.boxes)boxes.add(nums(b));
                jsonParts.add("{\"name\":\""+p.name+"\",\"parent\":"+parts.indexOf(p.parent)+",\"pivot\":"+nums(p.rotationPointX,p.rotationPointY,p.rotationPointZ)+",\"rotation\":"+nums(p.rotateAngleX,p.rotateAngleY,p.rotateAngleZ)+",\"visible\":"+(p.showModel&&!p.isHidden)+",\"boxes\":"+boxes+"}");}
            all.add("\""+name+"\":{\"texture\":["+model.textureWidth+","+model.textureHeight+"],\"parts\":"+jsonParts+"}");
        }catch(Exception e){System.err.println(name+": "+e);}
        System.out.println(all);
    }
    static void add(Set<ModelRenderer> active,ModelRenderer p){if(active.add(p))for(ModelRenderer c:p.children)add(active,c);}
}
