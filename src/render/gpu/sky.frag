#version 430 core
in vec2 uv;out vec4 color;uniform mat4 Inv;uniform vec3 Eye;uniform float Clock;
float noise(vec2 p){
 vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
 vec4 h=fract(sin(vec4(dot(i,vec2(127.1,311.7)),dot(i+vec2(1,0),vec2(127.1,311.7)),dot(i+vec2(0,1),vec2(127.1,311.7)),dot(i+1.,vec2(127.1,311.7))))*43758.5);
 return mix(mix(h.x,h.y,f.x),mix(h.z,h.w,f.x),f.y);
}
void main(){
 vec4 p=Inv*vec4(uv*2.-1.,1,1);vec3 d=normalize(p.xyz/p.w-Eye);
 float mu=dot(d,normalize(vec3(-.48,.82,-.56)));
 float air=exp(-max(d.y,0.)*3.2);
 vec3 rayleigh=vec3(.26,.50,.79)*(0.75+0.25*mu*mu);
 vec3 sky=mix(rayleigh,vec3(.76,.82,.84),air);
 sky+=vec3(1,.78,.46)*(.15*pow(max(mu,0.),24.)+1.6*smoothstep(.99975,.99993,mu));
 if(d.y>.025){vec2 q=d.xz/max(d.y,.025)*2.+vec2(Clock*.006,0);
 float cloud=.55*noise(q)+.28*noise(q*2.03+17.)+.13*noise(q*4.13-9.)+.04*noise(q*8.31);
 sky=mix(sky,vec3(.96,.94,.89),smoothstep(.52,.70,cloud)*.62*smoothstep(.025,.17,d.y));}
 color=vec4(sky,1);
}
