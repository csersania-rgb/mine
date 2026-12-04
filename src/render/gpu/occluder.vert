#version 430 core
struct Chunk {vec4 bounds;vec4 vertical;uvec4 draw;};
layout(std430,binding=1) readonly buffer Chunks {Chunk chunks[];};
uniform mat4 VP;
uniform vec3 Origin,Eye;
uniform float Near;
const int corners[36]=int[](0,1,3,0,3,2,4,6,7,4,7,5,0,4,5,0,5,1,
                            2,3,7,2,7,6,0,2,6,0,6,4,1,5,7,1,7,3);
void main(){
    vec4 b=chunks[gl_InstanceID].bounds;
    vec3 lo=vec3(b.x,-512.,b.y)+.02,hi=vec3(b.x+b.z,b.w,b.y+b.z)-.02;
    if(b.w<=-512. || distance(b.xy+b.z*.5,Eye.xz)>Near ||
        all(greaterThanEqual(Eye,lo)) && all(lessThanEqual(Eye,hi))){
        gl_Position=vec4(2,2,2,1);return;
    }
    int i=corners[gl_VertexID];
    vec3 p=mix(lo,hi,vec3(i&1,(i>>1)&1,i>>2));
    gl_Position=VP*vec4(p-Origin,1);
}
