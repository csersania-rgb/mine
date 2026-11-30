#version 100
attribute vec3 position;
attribute vec2 texcoord;
uniform mat4 Model;
uniform mat4 Projection;
uniform vec3 Origin;
varying highp vec2 uv;
void main() {
    uv = texcoord;
    vec3 local = (Model * vec4(position, 1.0)).xyz - Origin;
    gl_Position = Projection * vec4(local, 1.0);
}
