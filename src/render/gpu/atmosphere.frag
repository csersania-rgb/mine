#version 430 core
layout(binding=4) uniform sampler2D Scene;
layout(binding=5) uniform sampler2D Depth;
layout(binding=6) uniform sampler2DShadow ShadowMap;
layout(binding=8) uniform sampler2DShadow FarMap;
uniform mat4 FarLight;
uniform float ShadowRange;
float visibility(sampler2DShadow depth, mat4 projection, vec3 p) {
 vec3 q=(projection*vec4(p,1.)).xyz*.5+.5;
 if(any(lessThan(q,vec3(0))) || any(greaterThan(q,vec3(1))))return 1.;
 vec2 texel=2./vec2(textureSize(depth,0));
 float lit=0.;
 for(int i=0;i<4;i++){
    vec2 offset=(vec2(i&1,i>>1)-.5)*texel;
    lit+=.25*texture(depth,vec3(q.xy+offset,q.z-.001));
 }
 float edge=smoothstep(.32,.49,max(abs(q.x-.5),abs(q.y-.5)));
 return mix(lit,1.,edge);
}
uniform float Day;uniform vec3 Sun;uniform mat4 Inv,Light;uniform vec3 Eye,Origin;uniform int Dof;uniform float Range;
layout(binding=11) uniform sampler3D WeatherNoise;
layout(binding=12) uniform sampler2D Clouds;
uniform vec3 Solar,Delta;
uniform mat4 Prev;
uniform float Blur;uniform vec2 JitterDelta;
vec3 skyColor(vec3 d){
 float mu=max(0.,dot(d,Sun));
 float horizon=exp(-max(d.y,0.)*3.2);
 vec3 night=mix(vec3(.013,.014,.016),vec3(.033,.035,.037),horizon);
 vec3 sky=mix(night,mix(vec3(.24,.46,.74),vec3(.76,.82,.84),horizon),Day);
 sky+=vec3(1.,.77,.48)*pow(max(dot(Solar,d),0.),48.)*.17;
 vec3 side=normalize(cross(Sun,vec3(0,1,0)));
 vec2 disc=vec2(dot(d,side),dot(d,cross(side,Sun)))/.018;
 float r=length(disc), aa=max(fwidth(r),.002);
 if(mu>.99 && r<1.+aa){
    float limb=sqrt(max(0.,1.-r*r));
    float maria=textureLod(WeatherNoise,vec3(disc*.065+.4,.37),0.).r;
    float craters=textureLod(WeatherNoise,vec3(disc*.4+.64,.79),0.).r;
    vec3 surface=Solar.y>0.?vec3(1.5,1.32,1.04)*(.75+.25*limb):
        vec3(.80,.85,.92)*(.48+.4*maria+.12*craters)*(.48+.52*limb);
    sky=mix(sky,surface,1.-smoothstep(1.-aa,1.+aa,r));
 }
 return sky;
}
in vec2 uv;out vec4 color;
vec3 point(vec2 q){vec4 p=Inv*vec4(q*2.-1.,texture(Depth,q).r*2.-1.,1.);return p.xyz/p.w;}
vec4 fogAlong(vec3 direction,float len){
 // Integrate near-field height fog along the view ray. Sun visibility at each
 // sample gives shafts behind trees and ridges. Analytic extinction beyond it.
 float phase=.18+.82*pow(max(dot(direction,Sun),0.),8.);
 float trans=1.;vec3 scattered=vec3(0);
 const int steps=8;
 float spacing=len/float(steps);
 for(int i=0;i<steps;i++){
    vec3 s=Eye+direction*(float(i)+.5)*spacing;
    float density=mix(.00035,.0028,Day)*exp(-max(Origin.y+s.y-10.,0.)/64.);
    float stepT=exp(-density*spacing);
    float radial=length((s-Eye).xz);
    float split=smoothstep(22.,48.,radial);
    float light=1.;
    if(radial<ShadowRange && Sun.y>.005){
        float near=split<1.?visibility(ShadowMap,Light,s):1.;
        float far=split>0.?visibility(FarMap,FarLight,s):1.;
        light=mix(mix(near,far,split),1.,smoothstep(.8*ShadowRange,ShadowRange,radial));
    }
    scattered+=trans*(1.-stepT)*mix(vec3(.055,.056,.058),vec3(.51,.64,.75)+vec3(.98,.80,.51)*phase*light*smoothstep(.005,.085,Sun.y),Day);trans*=stepT;
 }
 return vec4(scattered,trans);
}
void main(){
 vec3 p=point(uv),direction=normalize(p-Eye);float dist=min(length(p-Eye),Range);
 vec2 pixel=1./textureSize(Scene,0);vec4 scene=texelFetch(Scene,ivec2(gl_FragCoord.xy),0);
 float coverage=scene.a;
 vec3 base=scene.rgb/max(coverage,.0001);
 vec3 sky=skyColor(direction);
 if(Blur>0. && texture(Depth,uv).r<1.){
    vec4 previous=Prev*vec4(p+Delta,1.);
    if(previous.w>0.){
       vec2 velocity=(previous.xy/previous.w*.5+.5-uv)/pixel-JitterDelta;
       float speed=length(velocity);
       vec2 trail=velocity*(Blur*min(1.,24./max(speed,.001)))*pixel;
       if(speed*Blur>1.){
          vec3 sum=base;float total=1.;
          for(int i=1;i<=6;i++){
             vec2 at=clamp(uv+trail*(float(i)/6.),pixel*.5,1.-pixel*.5);
             float depth=length(point(at)-Eye);
             float weight=1.-smoothstep(.02,.10,abs(depth-dist)/max(dist,1.));
             vec4 tap=texture(Scene,at);sum+=weight*tap.rgb;total+=weight*tap.a;
          }
          base=sum/total;
       }
    }
 }
 float focus=Dof!=0?clamp(length(point(vec2(.5))-Eye),3.,90.):0.;
 float radius=Dof!=0?min(4.,abs(dist-focus)/max(dist,.15)*2.6):0.;
 vec3 blur=vec3(0),bloom=vec3(0);float weights=0.;
 for(int i=0;i<8;i++){
    vec2 a=vec2(cos(i*.7854),sin(i*.7854));vec2 at=uv+a*pixel*radius;
    if(radius>.2){ float w=step(dist*.72,length(point(at)-Eye))+.01;vec4 tap=texture(Scene,at);blur+=tap.rgb*w;weights+=w*tap.a; }
    bloom+=clamp(texture(Scene,uv+a*pixel*3.).rgb-.84,0.,4.);
 }
 if(weights>0.)base=mix(base,blur/weights,smoothstep(.2,1.4,radius));
 base+=bloom*.035;
 vec4 cloud=texture(Clouds,uv);
 float len=min(dist,90.);
 vec4 fog=fogAlong(direction,len);
 if(coverage<1.){
    vec4 skyFog=coverage==0. || len==min(Range,90.) ? fog : fogAlong(direction,min(Range,90.));
    sky=(sky*skyFog.a+skyFog.rgb)*(1.-cloud.a)+cloud.rgb;
    if(coverage==0.){color=vec4(sky,1.);return;}
 }
 vec3 fogged=base*fog.a+fog.rgb;
 float farFog=1.-exp(-max(dist-len,0.)*.00016);
 vec3 groundColor=mix(fogged,vec3(.72,.79,.83)*mix(.12,1.,Day),farFog*.91);
 float vertical=abs(direction.y)>.0001?direction.y:(direction.y<0.?-.0001:.0001);
 float first=min((310.-Origin.y-Eye.y)/vertical,(450.-Origin.y-Eye.y)/vertical);
 float last=max((310.-Origin.y-Eye.y)/vertical,(450.-Origin.y-Eye.y)/vertical);
 last=min(last,Range/max(length(direction.xz),.001));
 float entry=max(first,0.);
 float fraction=clamp((length(p-Eye)-entry)/max(last-entry,.001),0.,1.);
 if(last>entry && cloud.a>.0001 && fraction>0.){
    float alpha=1.-pow(max(1.-cloud.a,.00001),fraction);
    groundColor=groundColor*(1.-alpha)+cloud.rgb*(alpha/cloud.a);
 }
 color=vec4(mix(sky,groundColor,coverage),1.);
}
