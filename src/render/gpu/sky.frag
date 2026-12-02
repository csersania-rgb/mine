#version 430 core
in vec2 uv;out vec4 color;uniform mat4 Inv;uniform vec3 Eye;uniform float Clock;
layout(binding=11) uniform sampler3D WeatherNoise;
float volume(vec3 p){
 vec3 f=fract(p);
 return textureLod(WeatherNoise,(floor(p)+f*f*(3.-2.*f)+.5)/64.,0.).r;
}
uniform vec3 Origin,Sun;uniform float Day,Range;
layout(binding=5) uniform sampler2D Depth;
void main(){
 vec4 p=Inv*vec4(uv*2.-1.,0,1);vec3 d=normalize(p.xyz/p.w-Eye);
 vec3 camera=Origin+Eye;
 vec3 scattered=vec3(0);float trans=1.;
 {
    float vertical=abs(d.y)>.0001?d.y:(d.y<0.?-.0001:.0001);
    float a=(310.-camera.y)/vertical,b=(450.-camera.y)/vertical;
    float entry=max(0.,min(a,b));
    float limit=Range/max(length(d.xz),.001);
    float depth=texture(Depth,uv).r;
    vec4 ground=Inv*vec4(uv*2.-1.,depth*2.-1.,1.);
    float stop=depth<1.?length(ground.xyz/ground.w-Eye):1e5;
    float exitDist=min(min(limit,stop),max(a,b));
    float stepLen=(exitDist-entry)/16.;
    if(stepLen>0.)for(int i=0;i<16;i++){
        vec3 s=camera+d*(entry+(float(i)+.5)*stepLen);
        float height=clamp((s.y-310.)/140.,0.,1.);
        vec3 q=(s+vec3(Clock*1.4,0.,Clock*.3))*.005;
        float n=volume(q)*.68+volume(q*2.03)*.24+volume(q*4.12)*.08;
        float density=max(0.,n-.48)*smoothstep(0.,.19,height)*smoothstep(0.,.26,1.-height);
        density*=1.-smoothstep(Range*.80,Range,length((s-camera).xz));
        float t=exp(-density*stepLen*.085);
        vec3 cloud=mix(vec3(mix(.045,.090,height)),mix(vec3(.48,.55,.62),vec3(.98,.97,.93),height),Day);
        scattered+=trans*(1.-t)*cloud;trans*=t;
        if(trans<.025)break;
    }

 }
 color=vec4(scattered,1.-trans);
}
