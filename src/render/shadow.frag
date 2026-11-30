#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Texture;
void main(){
    if(texture2D(Texture,uv).a<0.45)discard;
    float z=gl_FragCoord.z*255.0;
    gl_FragColor=vec4(floor(z)/255.0,fract(z),0.0,1.0);
}
