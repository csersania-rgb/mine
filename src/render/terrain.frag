#version 100
precision highp float;
uniform sampler2D Texture;
uniform sampler2D ShadowMap;
varying highp vec3 shadowCoord;
float lit(vec2 offset) {
    vec2 depth=texture2D(ShadowMap,shadowCoord.xy+offset/2048.0).rg;
    return step(shadowCoord.z-0.00018,depth.x+depth.y/255.0);
}
uniform vec3 Eye;
uniform float RiverTime;
uniform float LightHeight;
uniform float Distance;uniform float Cutout;uniform float Day;
uniform vec3 Mist;
varying highp vec2 uv;
varying lowp vec4 tint;
varying highp vec3 pos;
varying lowp float stream;
varying mediump vec3 waterProfile;
float waterNoise(vec2 p){
    vec2 f=fract(p);
    f=f*f*(3.-2.*f);
    vec2 cell=floor(p);
    vec4 corners=vec4(cell.x+cell.y*57.)+vec4(0.,1.,57.,58.);
    vec4 n=fract(sin(mod(corners,256.))*4375.8);
    return mix(mix(n.x,n.y,f.x),mix(n.z,n.w,f.x),f.y);
}
void main() {
    float dist = length(pos - Eye);
    vec4 sampleColor=texture2D(Texture,uv);
    // Filter distant surfaces with the prefiltered miniatures in the last atlas cell.
    vec4 filtered = texture2D(Texture, (vec2(896.5)+floor(uv*8.0)*16.0+fract(uv*8.0)*15.0)/1024.0);
    vec2 tile=floor(uv*8.);float id=tile.y*8.+tile.x;
    if((Cutout>.5 || (id!=7. && id!=55.)) && mix(sampleColor.a,filtered.a,smoothstep(6.0,32.0,dist))<0.45)discard;
    vec3 texel=mix(filtered.rgb,sampleColor.rgb,sampleColor.a);
    vec3 col = mix(texel, filtered.rgb, smoothstep(16.0, 70.0, dist)*0.90) * tint.rgb;
    if (stream > 0.0) {
        float phase=fract(RiverTime*.25);
        vec2 flow=length(waterProfile.xy)>.01?waterProfile.xy:vec2(.09,.045);
        vec2 a=pos.xz-flow*(4.*phase), b=pos.xz-flow*(4.*fract(phase+.5));
        float w=abs(phase*2.-1.);
        float ripple=mix(waterNoise(a*2.5),waterNoise(b*2.5),smoothstep(0.,1.,w));
        float reflection=smoothstep(.36,.85,ripple)*(1.+waterProfile.z);
        col = vec3(.23,.44,.43) + vec3(0.04,0.055,0.05) * reflection * (1.0-smoothstep(12.0,58.0,dist));
    }
    if(all(greaterThan(shadowCoord,vec3(0.002))) && all(lessThan(shadowCoord,vec3(0.998)))) {
        float sun=(lit(vec2(-0.65,-0.65))+lit(vec2(0.65,-0.65))+lit(vec2(-0.65,0.65))+lit(vec2(0.65,0.65)))*0.25;
        float edge=max(abs(shadowCoord.x-0.5),abs(shadowCoord.y-0.5));
        col*=mix(vec3(0.60,0.66,0.72),vec3(1.0),mix(1.,max(sun,smoothstep(0.43,0.5,edge)),smoothstep(.005,.085,LightHeight)));
    }
    float haze = smoothstep(12.0, Distance * 1.45, dist) * 0.55;
    haze = max(haze, smoothstep(Distance * 0.74, Distance, dist));
    gl_FragColor = vec4(mix(col, Mist, haze)*mix(vec3(.13,.17,.26),vec3(1.),Day), 1.0);
}
