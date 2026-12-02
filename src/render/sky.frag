#version 100
precision highp float;
uniform vec2 Resolution;
uniform vec3 Forward;
uniform float Lens;
uniform float Clock,EyeY,Horizon;uniform vec2 EyeXZ; uniform vec3 Solar;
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
    float day=clamp((Solar.y+.12)*2.4,0.,1.);
    vec3 sun=Solar.y>=0.?Solar:-Solar;
    float glow=max(0.,dot(d,sun));
    float disc=length(cross(d,sun))/.018;
    col+=vec3(1.,.81,.55)*pow(glow,32.)*.19;
    if(glow>.99 && disc<1.)col=mix(vec3(.81,.84,.90)*(.72+.26*noise(d.xz*480.)),vec3(1.,.94,.77),day);
    float ray=(365.-EyeY)/d.y;
    float pixelFootprint=abs(ray)*Lens*2./Resolution.y/max(abs(d.y),.001)*.004;
    if(ray>0. && ray*length(d.xz)<Horizon){
        vec2 p=(EyeXZ+ray*d.xz+vec2(Clock,0.))*.004;
        float cloud=.5+.72*(noise(p)-.5)*(1.-smoothstep(.4,1.4,pixelFootprint))
                       +.28*(noise(p*2.04)-.5)*(1.-smoothstep(.4,1.4,pixelFootprint*2.04));
        col=mix(col,vec3(.94,.94,.91),smoothstep(.48,.65,cloud)*.7*(1.-smoothstep(.8*Horizon,Horizon,ray*length(d.xz))));
    }
    float a=atan(d.z,d.x);
    if(d.y<0.079+hill(a)) col=mix(mist,vec3(0.56,0.65,0.64),0.45);
    if(d.y<0.031+hill(a+1.6)*0.69) col=mix(mist,vec3(0.48,0.61,0.59),0.56);
    if(d.y<0.003) col=mist;
    float luminance=dot(col,vec3(.2126,.7152,.0722));
    vec3 night=vec3(.035,.037,.040)*luminance;
    if(glow>.99 && disc<1.)night=col*.8;
    gl_FragColor=vec4(mix(night,col,day),1.0);
}
