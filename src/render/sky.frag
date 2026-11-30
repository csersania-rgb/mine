#version 100
precision highp float;
uniform vec2 Resolution;
uniform vec3 Forward;
uniform float Lens;
uniform float Clock;
float hill(float a) {
    return sin(a*5.0+0.3)*0.025 + sin(a*13.0)*0.012 + sin(a*27.0)*0.008 + sin(a*61.0)*0.002;
}
float hash(vec2 p) { return fract(sin(dot(p,vec2(127.1,311.7)))*43758.54); }
float noise(vec2 p) {
    vec2 i=floor(p), f=fract(p);
    f=f*f*(3.0-2.0*f);
    return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.0),f.x),f.y);
}
void main() {
    vec2 uv=(gl_FragCoord.xy/Resolution*2.0-1.0)*vec2(Resolution.x/Resolution.y,1.0);
    vec3 r=normalize(cross(Forward,vec3(0,1,0)));
    vec3 d=normalize(Forward + Lens*(r*uv.x+cross(r,Forward)*uv.y));
    vec3 mist=vec3(0.75,0.80,0.73);
    vec3 col=mix(mist,vec3(0.42,0.68,0.72),smoothstep(0.0,0.55,d.y));
    vec3 sun=normalize(vec3(-0.48,0.82,-0.56));
    float glow=max(0.0, dot(d,sun));
    col=mix(col,vec3(1.0,0.85,0.58),pow(glow,27.0)*0.73);
    float disc=max(abs(d.x/d.z-sun.x/sun.z),abs(d.y/d.z-sun.y/sun.z));
    if(d.z<0.0 && disc<0.033) col=vec3(1.0,0.96,0.77);
    if(d.y>0.035) {
        vec2 p=floor((d.xz/d.y+vec2(Clock*0.003,0.0))*22.0)/22.0;
        float cloud=noise(p*0.45)*0.7+noise(p*1.9)*0.3;
        col=mix(col,vec3(1.0,0.94,0.80),smoothstep(0.62,0.68,cloud)*0.65*smoothstep(0.035,0.09,d.y));
    }
    float a=atan(d.z,d.x);
    if(d.y<0.079+hill(a)) col=mix(mist,vec3(0.56,0.65,0.64),0.45);
    if(d.y<0.031+hill(a+1.6)*0.69) col=mix(mist,vec3(0.48,0.61,0.59),0.56);
    if(d.y<0.003) col=mist;
    gl_FragColor=vec4(col,1.0);
}
