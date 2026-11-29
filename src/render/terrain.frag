#version 100
precision mediump float;
uniform sampler2D Texture;
uniform vec3 Eye;
uniform float Distance;
uniform vec3 Mist;
varying mediump vec2 uv;
varying lowp vec4 tint;
varying mediump vec3 pos;
void main() {
    vec3 col = texture2D(Texture, uv).rgb * tint.rgb;
    float dist = length(pos - Eye);
    float haze = smoothstep(12.0, Distance * 1.45, dist) * 0.55;
    haze = max(haze, smoothstep(Distance * 0.74, Distance, dist));
    gl_FragColor = vec4(mix(col, Mist, haze), 1.0);
}
