#version 430 core
layout(std430,binding=0) readonly buffer Vertices {uint packedWords[];};
uniform mat4 VP; uniform vec3 Origin;
out vec3 local; out vec2 uv; out vec4 tint;
flat out int tile; flat out int face;
const int corner[6]=int[](0,2,1,0,3,2);
void main(){
    int v=(gl_VertexID/6*4+corner[gl_VertexID%6])*5;
    uint word=packedWords[v+2],tex=packedWords[v+3];
    vec3 world=vec3(float(int(packedWords[v]))/128.,float(word&65535u)/16.-640.,float(int(packedWords[v+1]))/128.);
    local=world-Origin;
    uv=vec2(tex&65535u,tex>>16)/16.;
    tile=int((word>>16)&255u);face=int(word>>24);
    if(face==8)local.y=(float(word&65535u)-32768.)/1024.;
    tint=unpackUnorm4x8(packedWords[v+4]);gl_Position=VP*vec4(local,1);
}
