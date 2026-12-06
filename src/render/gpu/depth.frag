#version 430 core
layout(binding=9) uniform sampler2D Ready;
layout(binding=4) uniform sampler2DArray Albedo;
in vec2 uv;flat in int tile;
in vec3 local;flat in int face; flat in int rotation;
uniform vec3 Eye,Origin; uniform float TerrainRange,Near;uniform int Cutout;
uniform float TreeRange;
bool nativeAt(vec2 p){
    vec2 base=floor(Origin.xz/16.);
    ivec2 chunk=ivec2(base)+ivec2(floor((p+(Origin.xz-base*16.))/16.));
    vec2 center=vec2(chunk)*16.+8.;
    float ready=texelFetch(Ready,chunk&63,0).r;
    float radius=face==14 && ready>.9?min(Near,TreeRange):Near;
    return distance(center,Origin.xz+Eye.xz)<=radius && ready>.1;
}
bool hidePatch(vec2 p){
    if(face==7 || face==13 || face==14)return nativeAt(p);
    if(face>=9 && face<=12){
        const vec2 outward[4]=vec2[](vec2(0,-1),vec2(1,0),vec2(0,1),vec2(-1,0));
        vec2 side=outward[face-9]*.125;
        return nativeAt(p-side)||!nativeAt(p+side);
    }
    return false;
}
void main(){
 // Vertical skirts and seam fillers close the visible mesh only.
 if(face==15 || (face>=9 && face<=12) || hidePatch(local.xz))discard;
 if(tile==56 && texture(Albedo,vec3(uv,tile)).a<.42)discard;
 if(Cutout!=0 && (tile==7||tile==55)){
    vec2 rotated=uv;
    for(int turn=0;turn<rotation;turn++)rotated=vec2(-rotated.y,rotated.x);
    float alpha=texture(Albedo,vec3(rotated,tile)).a;
    if(alpha<.45)discard;
 }
}
