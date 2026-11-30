#version 100
precision mediump float;
uniform sampler2D Texture;
uniform vec3 Eye;
uniform float RiverTime;
uniform float Distance;
uniform vec3 Mist;
varying mediump vec2 uv;
varying lowp vec4 tint;
varying mediump vec3 pos;
varying lowp float stream;
void main() {
    float dist = length(pos - Eye);
    vec3 texel = texture2D(Texture, uv).rgb;
    // The last atlas row contains each material's average for distant subpixel details.
    vec3 average = texture2D(Texture, vec2(uv.x, 0.99)).rgb;
    vec3 col = mix(texel, average, smoothstep(16.0, 70.0, dist)*0.90) * tint.rgb;
    if (stream > 0.0) {
        float riffle = sin(pos.z*4.7 + sin(pos.x*2.4) - RiverTime*2.6);
        float broken = sin(pos.x*2.9 - pos.z*1.3 + RiverTime*0.6);
        float reflection = smoothstep(0.60, 0.96, riffle)*smoothstep(-0.1, 0.8, broken);
        col += vec3(0.07,0.1,0.09) * reflection * (1.0-smoothstep(12.0,58.0,dist));
    }
    float haze = smoothstep(12.0, Distance * 1.45, dist) * 0.55;
    haze = max(haze, smoothstep(Distance * 0.74, Distance, dist));
    gl_FragColor = vec4(mix(col, Mist, haze), 1.0);
}
