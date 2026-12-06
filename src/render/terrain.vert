#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
uniform mat4 Model;
uniform mat4 LightMatrix;
uniform vec3 Origin;
varying highp vec3 shadowCoord;
uniform mat4 Projection;
varying highp vec2 uv;
varying lowp vec4 tint;
varying highp vec3 pos;
varying lowp float stream;
varying mediump vec3 waterProfile;
void main() {
    vec4 p = Model * vec4(position, 1.0);
    vec4 local = vec4(p.xyz-Origin,1.0);
    shadowCoord=(LightMatrix*local).xyz*0.5+0.5;
    pos = p.xyz;
    stream = normal.w;
    waterProfile = normal.xyz;
    uv = texcoord;
    tint = color0 / 255.0;
    gl_Position = Projection * local;
}
