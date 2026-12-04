#version 430 core
layout(binding=4) uniform sampler2D Current;
layout(binding=5) uniform sampler2D Depth;
layout(binding=6) uniform sampler2D History;
uniform mat4 Inv, Prev;
uniform vec3 Delta;
uniform vec2 SampleOffset;
uniform int Valid;
in vec2 uv;
out vec4 color;

void main() {
    // The raster moves each frame. Accumulate on a fixed output grid.
    vec2 sampleUV = uv + SampleOffset;
    vec3 current = texture(Current, sampleUV).rgb;
    float depth = texture(Depth, sampleUV).r;
    color = vec4(current, depth);
    if (Valid == 0) return;

    vec4 point = Inv * vec4(uv * 2. - 1., depth * 2. - 1., 1.);
    vec4 previous = Prev * vec4(point.xyz + Delta * point.w, point.w);
    if (previous.w <= 0.) return;
    vec3 coord = previous.xyz / previous.w * .5 + .5;
    if (any(lessThanEqual(coord.xy, vec2(0.))) || any(greaterThanEqual(coord.xy, vec2(1.)))) return;
    vec4 history = texture(History, coord.xy);
    if (abs(history.a - coord.z) >= .002) return;

    const ivec2 offsets[4] = ivec2[](ivec2(1,0), ivec2(-1,0), ivec2(0,1), ivec2(0,-1));
    vec2 pixel = 1. / vec2(textureSize(Current, 0));
    vec3 lo = current, hi = current;
    for (int i = 0; i < 4; ++i) {
        vec3 tap = texture(Current, sampleUV + offsets[i] * pixel).rgb;
        lo = min(lo, tap);
        hi = max(hi, tap);
    }
    color.rgb = mix(current, clamp(history.rgb, lo, hi), .83);
}
