// Narrow Java reference for the dry-ground path in EntityLivingBase.moveEntityWithHeading,
// Entity.moveFlying and EntityLivingBase.jump. Not a substitute for the full game.
import java.nio.*;import java.nio.file.*;
public class MovementOracle {
    static float[] sine=new float[65536];
    static {for(int i=0;i<sine.length;i++)sine[i]=(float)Math.sin((double)i*Math.PI*2.0/65536.0);}
    static float sin(float x){return sine[(int)(x*10430.378F)&65535];}
    static float cos(float x){return sine[(int)(x*10430.378F+16384.0F)&65535];}
    public static void main(String[] args)throws Exception {
        ByteBuffer table=ByteBuffer.allocate(65536*4).order(ByteOrder.LITTLE_ENDIAN);for(float s:sine)table.putFloat(s);Files.write(Path.of(args[0]),table.array());
        StringBuilder all=new StringBuilder("[");
        for(int scenario=0;scenario<3;scenario++){
            if(scenario>0)all.append(',');float yaw=scenario==0?0F:37F;int block=scenario==2?79:1;
            all.append("{\"yaw\":").append(yaw).append(",\"block\":").append(block).append(",\"ticks\":[");
            double x=.5,y=1,z=.5,mx=0,my=0,mz=0;boolean ground=true;int jumpTicks=0;
            for(int tick=0;tick<80;tick++){
                float forward=tick<45?1F:0F,strafe=scenario!=0&&tick>=10&&tick<30?1F:0F;boolean sprint=tick>=10&&tick<30,sneak=tick>=35&&tick<45,jump=tick==15||(tick>=55&&tick<70);
                if(jumpTicks>0)--jumpTicks;if(Math.abs(mx)<.005)mx=0;if(Math.abs(my)<.005)my=0;if(Math.abs(mz)<.005)mz=0;
                float fwd=forward,side=strafe;if(sneak){fwd*=.3F;side*=.3F;}fwd*=.98F;side*=.98F;
                float friction=ground?(block==79?.98F:.6F)*.91F:.91F;
                float speed=(float)(0.10000000149011612D*(sprint?1.30000001192092896D:1D));
                float air=sprint?(float)((double).02F+(double).02F*.3D):.02F;
                float acceleration=ground?speed*(.16277136F/(friction*friction*friction)):air;
                if(jump&&ground&&jumpTicks==0){my=(double).42F;if(sprint){float angle=yaw*.017453292F;mx-=(double)(sin(angle)*.2F);mz+=(double)(cos(angle)*.2F);}jumpTicks=10;}
                if(!jump)jumpTicks=0;
                float norm=side*side+fwd*fwd;
                if(norm>=1E-4F){norm=(float)Math.sqrt((double)norm);if(norm<1F)norm=1F;norm=acceleration/norm;side*=norm;fwd*=norm;float s=sin(yaw*(float)Math.PI/180F),c=cos(yaw*(float)Math.PI/180F);mx+=(double)(side*c-fwd*s);mz+=(double)(fwd*c+side*s);}
                double dy=my;if(dy<0&&y+dy<1)dy=1-y;x+=mx;y+=dy;z+=mz;ground=my<0&&dy!=my;if(dy!=my)my=0;my=(my-.08D)*.9800000190734863D;mx*=(double)friction;mz*=(double)friction;
                if(tick>0)all.append(',');all.append("{\"input\":[").append(forward).append(',').append(strafe).append(',').append(jump).append(',').append(sneak).append(',').append(sprint).append("],\"position\":[").append(x).append(',').append(y).append(',').append(z).append("],\"velocity\":[").append(mx).append(',').append(my).append(',').append(mz).append("],\"ground\":").append(ground).append('}');
            }all.append("]}");
        }all.append(']');Files.writeString(Path.of(args[1]),all.toString());
    }
}
