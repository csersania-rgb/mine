#version 430 core
layout(binding=4) uniform sampler2DMS Scene;
layout(binding=5) uniform sampler2DMS Depth;
out vec4 color;
void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    vec4 sum = vec4(0.);
    float nearest = 1.;
    for (int i = 0; i < 4; ++i) {
        sum += texelFetch(Scene, p, i);
        nearest = min(nearest, texelFetch(Depth, p, i).r);
    }
    color = sum * .25; // Alpha is the fraction of samples covered by geometry.
    gl_FragDepth = nearest;
}
