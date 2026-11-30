#version 430 core
layout(binding=4) uniform sampler2DArray Albedo;
layout(binding=5) uniform sampler2DArray Detail;
layout(binding=6) uniform sampler2DShadow ShadowMap;
layout(binding=7) uniform sampler3D Radiance;
in vec3 local;in vec2 uv;in vec4 tint;flat in int tile;flat in int face;
uniform vec3 Origin,Eye,Grid,Hit;
uniform mat4 Light;
uniform float Range,Clock;uniform int GI;
out vec4 color;
const vec3 sun=vec3(-0.435,0.744,-0.508);
float sunlight(vec3 p){
    vec3 q=(Light*vec4(p,1)).xyz*0.5+0.5;
    if(any(lessThan(q,vec3(0)))||any(greaterThan(q,vec3(1))))return 1.;
    float sum=0.;
    for(int i=0;i<4;i++){
        vec2 o=(vec2(i&1,i>>1)-.5)*1.45/vec2(textureSize(ShadowMap,0));
        sum+=texture(ShadowMap,vec3(q.xy+o,q.z-.00023));
    }
    return mix(sum*.25,1.,smoothstep(.45,.5,max(abs(q.x-.5),abs(q.y-.5))));
}
vec4 cone(vec3 pos,vec3 direction){
    vec4 sum=vec4(0);float d=1.5;
    for(int i=0;i<6;i++){
        vec3 q=(pos+direction*d-Grid)/32.;
        if(any(lessThan(q,vec3(0)))||any(greaterThan(q,vec3(1))))break;
        float width=max(1.,d*.6);vec4 v=textureLod(Radiance,q,log2(width));
        sum+=(1.-sum.a)*v;d+=width;
    }
    return sum;
}
void main(){
    vec3 pos=local+Origin,view=normalize(Eye-local);float dist=length(local-Eye);
    float horizontal=length((local-Eye).xz);
    if(dist>Range || (face==7 && horizontal<140.) || (Range>160. && face<7 && horizontal>=140.))discard;
    bool model=tile==255;vec3 coord=vec3(uv,tile);
    vec2 dx=dFdx(uv),dy=dFdy(uv);
    vec3 flatNormal=normalize(cross(dFdx(local),dFdy(local)));
    if(face>0 && face<7 && tile!=7 && tile!=55 && tile!=9 && tile!=12){
        uvec3 block=uvec3(ivec3(floor(pos-flatNormal*.03)));
        uint h=block.x*1597334677u ^ block.y*3812015801u ^ block.z*2798796415u; h^=h>>16;
        int variant=int(h%3u);
        if(tile==0 && variant!=0)coord.z=57.+variant;
        if(tile>=18 && tile<=20 && variant==1)coord.z=float(tile+42);
        // Preserve vertical grain, grass edges and bedding on upright faces.
        if((h&1u)!=0u){coord.x=-coord.x;dx.x=-dx.x;dy.x=-dy.x;}
        if((face<=2 || tile==3 || tile==29 || tile==30 || tile==45) && (h&2u)!=0u){
            coord.xy=coord.yx;dx=dx.yx;dy=dy.yx;
        }
    }
    vec4 texel=model?vec4(1):textureGrad(Albedo,coord,dx,dy);
    if(texel.a<.45)discard;
    vec3 albedo=texel.rgb*tint.rgb;
    vec3 n=flatNormal;
    vec3 t=abs(n.y)>.8?vec3(1,0,0):normalize(cross(vec3(0,1,0),n));
    t=normalize(t-n*dot(t,n));vec3 b=cross(n,t);
    vec4 detail=model?vec4(.5,.5,.8,0):textureGrad(Detail,coord,dx,dy);
    n=normalize(n+t*(detail.r*2.-1.)*.65+b*(detail.g*2.-1.)*.65);
    bool water=tile==9 || tile==12;
    if(water){n=normalize(n+.08*vec3(sin(local.x*1.7+Origin.x*1.7+Clock),0,cos(pos.z*2.-Clock)));}
    float rough=clamp(detail.b,.12,1.), metal=detail.a, nl=max(dot(n,sun),0.);
    vec3 h=normalize(sun+view); float nv=max(dot(n,view),.025),nh=max(dot(n,h),0.);
    float a2=pow(rough,4.),den=nh*nh*(a2-1.)+1.;
    float D=a2/(3.14159*den*den+.0001), k=pow(rough+1.,2.)/8.;
    float G=nv/(nv*(1.-k)+k)*nl/(nl*(1.-k)+k);
    vec3 F=mix(vec3(.04),albedo,metal);F+=(1.-F)*pow(1.-max(dot(h,view),0.),5.);
    float shadow=sunlight(local);
    vec3 lit=albedo*(vec3(.43,.48,.52)+vec3(.64,.58,.49)*nl*shadow*(1.-metal))+
             F*D*G/(4.*nv+.001)*shadow;
    if(GI!=0 && !model && !water && dist<29.){
        vec3 start=pos+n*.9;
        vec4 indirect=(cone(start,normalize(n+t*.6))+cone(start,normalize(n-t*.6))+cone(start,normalize(n+b*.6)))/3.;
        lit+=albedo*(indirect.rgb*.43-vec3(indirect.a*.16))*(1.-smoothstep(14.,29.,dist));
    }
    if(water) {
        float fresnel=pow(1.-clamp(dot(view,normalize(vec3(n.x*.3,1.,n.z*.3))),0.,1.),3.);
        float ripple=sin(pos.x*.9+pos.z*1.8+Clock*1.3)*sin(pos.z*2.3-Clock);
        lit=mix(vec3(.18,.40,.39),vec3(.52,.68,.70),.18+.55*fresnel)
            *(.88+.12*shadow)+.012*ripple;
    }
    if(tile==11){
        float band=texel.b-texel.r;
        vec3 film=.5+.5*cos(6.283*(band*2.+(1.-nv)*.55+vec3(.17,.48,.81)));
        lit+=film*(.035+.19*abs(band)+.12*pow(1.-nv,2.));
    }
    if(face>0 && face<7 && all(equal(ivec3(floor(pos-n*.02)),ivec3(Hit)))){
        vec3 q=abs(fract(pos)-.5); float edge=max(min(q.x,q.y),max(min(q.x,q.z),min(q.y,q.z)));
        lit=mix(lit,vec3(1,.92,.59),0.37*smoothstep(.489,.5,edge));
    }
    // Fade the last visible band into the same horizon colour as the sky.
    lit=mix(lit,vec3(.76,.82,.84),smoothstep(.74*Range,Range,dist));
    color=vec4(lit,1.);
}
