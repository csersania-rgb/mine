#version 430 core
layout(binding=4) uniform sampler2D Scene;
layout(binding=5) uniform sampler2D Depth;
layout(binding=6) uniform sampler2DShadow ShadowMap;
uniform mat4 Inv,Light;uniform vec3 Eye,Origin;uniform int Dof;uniform float Range;
in vec2 uv;out vec4 color;
vec3 point(vec2 q){vec4 p=Inv*vec4(q*2.-1.,texture(Depth,q).r*2.-1.,1.);return p.xyz/p.w;}
void main(){
 vec3 p=point(uv),direction=normalize(p-Eye);float dist=min(length(p-Eye),Range);
 vec2 pixel=1./textureSize(Scene,0);vec3 base=texture(Scene,uv).rgb;
 float focus=Dof!=0?clamp(length(point(vec2(.5))-Eye),3.,90.):0.;
 float radius=Dof!=0?min(4.,abs(dist-focus)/max(dist,.15)*2.6):0.;
 vec3 blur=vec3(0),bloom=vec3(0);float weights=0.;
 for(int i=0;i<8;i++){
    vec2 a=vec2(cos(i*.7854),sin(i*.7854));vec2 at=uv+a*pixel*radius;
    if(radius>.2){ float w=step(dist*.72,length(point(at)-Eye))+.01;blur+=texture(Scene,at).rgb*w;weights+=w; }
    bloom+=max(texture(Scene,uv+a*pixel*3.).rgb-.84,0.);
 }
 base=mix(base,blur/max(weights,0.01),smoothstep(.2,1.4,radius))+bloom*.035;
 // Integrate near-field height fog along the view ray. Sun visibility at each
 // sample gives shafts behind trees and ridges. Analytic extinction beyond it.
 float len=min(dist,90.),phase=.18+.82*pow(max(dot(direction,normalize(vec3(-.48,.82,-.56))),0.),8.);
 float trans=1.;vec3 scattered=vec3(0);
 for(int i=0;i<8;i++){
    vec3 s=Eye+direction*(float(i)+.5)*len/8.;
    float density=.0028*exp(-max(Origin.y+s.y-10.,0.)/64.);
    float stepT=exp(-density*len/8.);
    vec3 q=(Light*vec4(s,1.)).xyz*.5+.5;
    float light=1.;if(all(greaterThan(q,vec3(0)))&&all(lessThan(q,vec3(1))))light=texture(ShadowMap,vec3(q.xy,q.z-.001));
    scattered+=trans*(1.-stepT)*(vec3(.51,.64,.75)+vec3(.98,.80,.51)*phase*light);trans*=stepT;
 }
 vec3 fogged=base*trans+scattered;
 float farFog=1.-exp(-max(dist-len,0.)*.00016);
 color=vec4(mix(fogged,vec3(.72,.79,.83),farFog*.91),1.);
}
