#version 430 core
layout(std430,binding=0) readonly buffer Vertices {uint packedWords[];};
uniform vec3 Eye; uniform mat4 VP; uniform vec3 Origin;
centroid out vec2 groundNormalXZ; centroid out vec4 waterProfile;
out vec3 local; out vec2 uv; centroid out vec4 tint;
flat out uint edges; flat out int rotation;flat out int tile; flat out int face;
void main(){
    int v=gl_VertexID*6;
    uint word=packedWords[v+2],tex=packedWords[v+3];
    vec3 world=vec3(float(int(packedWords[v]))/128.,float(word&65535u)/16.-640.,float(int(packedWords[v+1]))/128.);
    local=world-Origin;
    uv=vec2(tex&65535u,tex>>16)/16.;
    tile=int((word>>16)&255u);face=int((word>>24)&15u);rotation=int((word>>28)&3u);edges=packedWords[v+5];
    waterProfile=vec4(3.,0.,0.,0.);
    if((tile==9 || tile==12) && face!=8){
        if(edges!=0u)waterProfile=vec4(float(edges&255u)/8.,(vec2((edges>>8)&255u,(edges>>16)&255u)-128.)/126.,float(edges>>24)/255.);
        edges=0u;
    }
    groundNormalXZ=vec2(edges & 65535u, edges >> 16u)/32767.5-1.;
    if(face==7 || face==13)edges=0u;
    if(face==8)local.y=(float(word&65535u)-32768.)/1024.;
    if(tile==56){
        float fade=1.-smoothstep(20.,46.,length((local-Eye).xz));
        float base=floor(world.y);
        local.y-= (world.y-base)*(1.-fade);
        if(fade==0.)local.y-=.015;
    }
    tint=unpackUnorm4x8(packedWords[v+4]);
    vec3 raster=local;
    // Cover the subpixel rounding difference where a greedy quad meets two
    // shorter edges. Keep material coordinates and the lighting position exact.
    if(face>=1 && face<=6 && tile!=9 && tile!=12){
        const vec3 U[6]=vec3[](vec3(1,0,0),vec3(1,0,0),vec3(1,0,0),vec3(-1,0,0),vec3(0,0,-1),vec3(0,0,1));
        const vec3 V[6]=vec3[](vec3(0,0,1),vec3(0,0,-1),vec3(0,-1,0),vec3(0,-1,0),vec3(0,-1,0),vec3(0,-1,0));
        int corner=gl_VertexID&3;
        float pad=clamp(length(local-Eye)*.000012,.000012,.003);
        raster+=pad*(U[face-1]*(corner==1 || corner==2?1.:-1.)+V[face-1]*(corner>=2?1.:-1.));
    }
    gl_Position=VP*vec4(raster,1);
    // Stitch faces fill only uncovered pixels when they meet a native bank.
    if(face>=9 && face<=12 || face==15)gl_Position.z+=gl_Position.w*0.00000048;

}
