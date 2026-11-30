#version 430 core
layout(binding=4) uniform sampler2D Current;
layout(binding=5) uniform sampler2D Depth;
layout(binding=6) uniform sampler2D History;
uniform mat4 Inv,Prev;uniform vec3 Delta;uniform int Valid;
in vec2 uv;out vec4 color;
void main(){
 float z=texture(Depth,uv).r;if(Valid==0){color=vec4(texture(Current,uv).rgb,z);return;} vec4 p=Inv*vec4(uv*2.-1.,z*2.-1.,1.);
 vec4 prev=Prev*vec4(p.xyz/p.w+Delta,1.);
 vec3 ndc=prev.xyz/prev.w*.5+.5;
 vec4 old=texture(History,ndc.xy);vec3 cur=texture(Current,uv).rgb;
 vec3 lo=cur,hi=cur;vec2 px=1./textureSize(Current,0);
 for(int i=0;i<4;i++){vec2 offset=vec2(i==0?1:i==1?-1:0,i==2?1:i==3?-1:0);
 vec3 n=texture(Current,uv+offset*px).rgb;lo=min(lo,n);hi=max(hi,n);}
 float w=(Valid!=0&&prev.w>0.&&all(greaterThan(ndc.xy,vec2(0)))&&all(lessThan(ndc.xy,vec2(1)))&&abs(old.a-ndc.z)<.002)? .83:0.;
 color=vec4(mix(cur,clamp(old.rgb,lo,hi),w),z);
}
