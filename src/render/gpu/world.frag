#version 430 core
layout(binding=9) uniform sampler2D Ready;
layout(binding=4) uniform sampler2DArray Albedo;
layout(binding=5) uniform sampler2DArray Detail;
layout(binding=6) uniform sampler2DShadow ShadowMap;
layout(binding=7) uniform sampler3D Radiance;
in vec2 groundNormalXZ; in vec4 waterProfile;
in vec3 local;in vec2 uv;in vec4 tint;flat in int tile;flat in int face;
flat in uint edges;flat in int rotation;
uniform float Near,Day;uniform int Cutout;uniform vec3 Sun;
uniform vec3 Origin,Eye,Grid,Hit;
layout(binding=10) uniform sampler2DShadow MovingMap;uniform mat4 MovingLight;uniform mat4 Light,FarLight;layout(binding=8) uniform sampler2DShadow FarMap;
uniform float Range,Clock,ShadowRange;uniform int GI;
out vec4 color;
#define sun Sun
// A fixed tent kernel stays attached to the receiver as the sun moves.
// Project each PCF tap onto the actual receiver plane, including on LOD slopes.
vec2 receiverSlope(mat4 projection, vec3 normal){
    mat3 axes=transpose(mat3(projection));
    vec3 plane=vec3(dot(normal,axes[0])/dot(axes[0],axes[0]),
                    dot(normal,axes[1])/dot(axes[1],axes[1]),
                    dot(normal,axes[2])/dot(axes[2],axes[2]));
    if(abs(plane.z)<1e-5)return vec2(0.);
    return clamp(-plane.xy/plane.z,vec2(-3.),vec2(3.));
}
float softShadow(sampler2DShadow depth,vec3 q,float bias,float radius,vec2 slope){
    vec2 texel=radius/vec2(textureSize(depth,0));
    float sum=0.;
    for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
        float weight=float((2-abs(x))*(2-abs(y)));
        vec2 offset=vec2(x,y)*texel;
        sum+=weight*texture(depth,vec3(q.xy+offset,q.z+dot(slope,offset)-bias));
    }
    return sum/16.;
}
float farVisibility(sampler2DShadow depth, mat4 projection, vec3 p, vec3 normal) {
    vec3 q=(projection*vec4(p,1)).xyz*.5+.5;
    if(any(lessThan(q,vec3(.002))) || any(greaterThan(q,vec3(.998)))) return 1.;
    float edge=smoothstep(.41,.495,max(abs(q.x-.5),abs(q.y-.5)));
    return mix(softShadow(depth,q,.000035,1.1,receiverSlope(projection,normal)),1.,edge);
}
vec2 nearVisibility(sampler2DShadow depth, mat4 projection, vec3 p, vec3 normal) {
    vec3 q=(projection*vec4(p,1)).xyz*.5+.5;
    if(any(lessThan(q,vec3(0))) || any(greaterThan(q,vec3(1)))) return vec2(0.,1.);
    float edge=smoothstep(.32,.49,max(abs(q.x-.5),abs(q.y-.5)));
    return vec2(softShadow(depth,q,.000008,1.65,receiverSlope(projection,normal))*(1.-edge),edge);
}
float horizonStrength(){ return smoothstep(.005,.085,Sun.y); }
float sunlight(vec3 p,vec3 normal){
    float fade=1.-smoothstep(ShadowRange*.85,ShadowRange,length((p-Eye).xz));
    if(fade<=0.) return 1.;
    vec2 near=nearVisibility(ShadowMap,Light,p,normal);
    if(near.y==0.) return mix(1.,near.x,fade);
    float far=farVisibility(FarMap,FarLight,p,normal);
    return mix(1.,near.x+near.y*far,fade);
}
vec4 cone(vec3 pos,vec3 direction){
    vec4 sum=vec4(0);float d=1.5;
    for(int i=0;i<6;i++){
        vec3 q=(pos+direction*d-Grid)/32.;
        if(any(lessThan(q,vec3(0)))||any(greaterThan(q,vec3(1))))break;
        float width=max(1.,d*.6);vec4 v=textureLod(Radiance,q,log2(width));
        sum+=(1.-sum.a)*v;d+=width;
    }
    return sum;
}
uniform float TreeRange;
bool nativeAt(vec2 p){
    vec2 base=floor(Origin.xz/16.);
    ivec2 chunk=ivec2(base)+ivec2(floor((p+(Origin.xz-base*16.))/16.));
    vec2 center=vec2(chunk)*16.+8.;
    float ready=texelFetch(Ready,chunk&63,0).r;
    float radius=face==14 && ready>.9?min(Near,TreeRange):Near;
    return distance(center,Origin.xz+Eye.xz)<=radius && ready>.1;
}
bool hidePatch(vec2 p){
    if(face==7 || face==13 || face==14 || face==15)return nativeAt(p);
    if(face>=9 && face<=12){
        const vec2 outward[4]=vec2[](vec2(0,-1),vec2(1,0),vec2(0,1),vec2(-1,0));
        vec2 side=outward[face-9]*.125;
        return nativeAt(p-side)||!nativeAt(p+side);
    }
    return false;
}
vec3 diffuseLight(float direct){
    return vec3(.43,.48,.52)+vec3(.64,.58,.49)*direct;
}
float turfSide(vec3 normal,vec3 view){
    // A sloping heightfield represents horizontal turf and vertical soil faces.
    float side=max(dot(normal.xz,view.xz),0.);
    return side/max(side+max(normal.y,0.)*max(view.y,.12),.001);
}
float foamCells(vec2 p){
    p*=4.;
    vec2 cell=floor(p), f=fract(p)-.5;
    vec2 jitter=fract(sin(vec2(dot(cell,vec2(37.,19.)),dot(cell,vec2(13.,71.))))*4358.)-.5;
    float radius=.10+.11*fract(jitter.x*5.);
    float d=length(f-jitter*.44);
    float aa=clamp(fwidth(d),.02,.12);
    return 1.-smoothstep(radius-aa,radius+aa,d);
}
void main(){
    vec3 pos=local+Origin,view=normalize(Eye-local);float dist=length(local-Eye);
    float horizontal=length((local-Eye).xz);
    vec3 receiverNormal=normalize(cross(dFdx(local),dFdy(local)));
    if(horizontal>Range || hidePatch(local.xz))discard;
    vec3 flatNormal=receiverNormal;
    if(face==7 || face==13) {
        flatNormal=normalize(vec3(groundNormalXZ.x,sqrt(max(1.-dot(groundNormalXZ,groundNormalXZ),.00001)),groundNormalXZ.y));
    }
    if((face==13 || face==7) && tile!=9 && tile!=12){
        vec3 soil=textureLod(Albedo,vec3(.5,.5,1.),7.).rgb*.76;
        float side=turfSide(flatNormal,view)*tint.a;
        vec3 base=tint.rgb;
        if(horizontal<220.){
            vec3 detail=texture(Albedo,vec3(pos.xz,tile)).rgb;
            vec3 avg=textureLod(Albedo,vec3(.5,.5,tile),7.).rgb;
            base*=mix(clamp(detail/max(avg,.03),.55,1.6),vec3(1.),smoothstep(75.,220.,horizontal));
        }
        vec3 ground=mix(base,soil,side);
        ground*=diffuseLight(max(dot(flatNormal,Sun),0.)*sunlight(local,receiverNormal)*horizonStrength());
        vec3 horizon=mix(ground,vec3(.76,.82,.84),smoothstep(.74*Range,Range,horizontal));
        color=vec4(horizon*mix(vec3(.13,.17,.26),vec3(1.),Day),1.);
        return;
    }
    bool model=tile==255;vec3 coord=vec3(uv,tile);
    vec2 dx=dFdx(uv),dy=dFdy(uv);
    if(rotation!=0){
        for(int turn=0;turn<rotation;turn++){coord.xy=vec2(-coord.y,coord.x);dx=vec2(-dx.y,dx.x);dy=vec2(-dy.y,dy.x);}
    }
    vec4 texel=model?vec4(1):textureGrad(Albedo,coord,dx,dy);
    bool leaf=(tile==7 || tile==55);
    if(tile!=9 && tile!=12 && texel.a<.45 && (!leaf || Cutout!=0))discard;
    if(edges!=0u){
        vec2 f=clamp(uv,0.,1.);
        vec4 delta=vec4(f.x,1.-f.x,f.y,1.-f.y);
        vec4 along=vec4(pos.x+pos.y+pos.z)-delta;
        vec4 width=.15+.045*sin(along*18.)+.024*sin(along*39.);
        vec4 weight=1.-smoothstep(vec4(0.),width,delta);
        for(int i=0;i<4;i++){
            uint layer=(edges>>(8*i))&255u;
            if(layer!=0u && weight[i]>.001){
                vec2 other=f;
                if(i<2)other.x=1.-f.x;else other.y=1.-f.y;
                texel.rgb=mix(texel.rgb,textureGrad(Albedo,vec3(other,float(layer-1u)),dFdx(uv),dFdy(uv)).rgb,weight[i]*.5);
            }
        }
    }
    if(face==7 && tile==0){
        texel.rgb=mix(texel.rgb,textureLod(Albedo,vec3(.5,.5,1.),7.).rgb*.76,turfSide(flatNormal,view));
    }
    vec3 albedo=texel.rgb*tint.rgb;
    vec3 n=flatNormal;
    vec3 t=abs(n.y)>.8?vec3(1,0,0):normalize(cross(vec3(0,1,0),n));
    t=normalize(t-n*dot(t,n));vec3 b=cross(n,t);
    vec4 detail=model?vec4(.5,.5,.8,0):textureGrad(Detail,coord,dx,dy);
    n=normalize(n+t*(detail.r*2.-1.)*.65+b*(detail.g*2.-1.)*.65);
    bool water=tile==9 || tile==12;
    if(water){n=normalize(n+.08*vec3(sin(local.x*1.7+Origin.x*1.7+Clock),0,cos(pos.z*2.-Clock)));}
    float rough=clamp(detail.b,.12,1.), metal=detail.a, nl=max(dot(n,sun),0.);
    vec3 h=normalize(sun+view); float nv=max(dot(n,view),.025),nh=max(dot(n,h),0.);
    float a2=pow(rough,4.),den=nh*nh*(a2-1.)+1.;
    float D=a2/(3.14159*den*den+.0001), k=pow(rough+1.,2.)/8.;
    float G=nv/(nv*(1.-k)+k)*nl/(nl*(1.-k)+k);
    vec3 F=mix(vec3(.04),albedo,metal);F+=(1.-F)*pow(1.-max(dot(h,view),0.),5.);
    float shadow=sunlight(local,receiverNormal);
    if(dist<22.){vec3 m=(MovingLight*vec4(local,1)).xyz*.5+.5;if(all(greaterThan(m,vec3(0)))&&all(lessThan(m,vec3(1))))shadow=min(shadow,texture(MovingMap,vec3(m.xy,m.z-.0009)));}
    float strength=horizonStrength();
    shadow=mix(1.,shadow,strength);
    vec3 lit=albedo*diffuseLight(nl*strength*shadow*(1.-metal))+
             F*D*G/(4.*nv+.001)*shadow*strength;
    if(GI!=0 && !model && !water && !leaf && dist<29.){
        vec3 start=pos+n*.9;
        vec4 indirect=(cone(start,normalize(n+t*.6))+cone(start,normalize(n-t*.6))+cone(start,normalize(n+b*.6)))/3.;
        lit+=albedo*(indirect.rgb*.43-vec3(indirect.a*.16))*(1.-smoothstep(14.,29.,dist));
    }
    if(tile==56){
        float blade=1.-clamp(uv.y,0.,1.);
        float light=(.46+.54*max(Sun.y,0.))*strength*shadow;
        lit=albedo*(.66+.52*light)*mix(.72,1.15,blade);
    }
    if(leaf){
        float wrap=.35+.65*abs(dot(n,sun));
        float through=max(0.,dot(-view,sun));
        float transmission=(1.-smoothstep(.25,.85,abs(dot(n,view))))*.32+.68;
        lit=albedo*(vec3(.52,.58,.49)+vec3(.60,.59,.40)*wrap*shadow*strength
            +vec3(.96,.87,.40)*through*through*transmission*(.2+.8*shadow)*strength);
    }
    if(water) {
        vec2 current=waterProfile.yz;
        // Two fixed, periodic phases advect crests along the flow. Interpolating
        // velocity times an ever-growing clock would stretch ripples at banks.
        float speed=length(current);
        vec2 k1=vec2(1.45,.83), k2=vec2(-1.02,2.14);
        vec2 p1=pos.xz;
        // Blend two bounded advection intervals so neighbouring flow directions
        // remain continuous even after hours of play.
        float cycle=fract(Clock*.25), phase2=fract(cycle+.5);
        vec2 velocity=speed>.01?current:vec2(.09,.045);
        vec2 st=p1-velocity*(4.*cycle);
        vec2 st2=p1-velocity*(4.*phase2);
        float blend=abs(2.*cycle-1.);
        vec2 phase=vec2(dot(st,k1),dot(st,k2));
        vec2 other=vec2(dot(st2,k1),dot(st2,k2));
        vec2 slope=mix(.022*k1*cos(phase.x)+.011*k2*cos(phase.y),
                       .022*k1*cos(other.x)+.011*k2*cos(other.y),blend);
        slope*=1.-smoothstep(.25,2.,length(fwidth(pos.xz)));
        bool lip=(face>=3 && face<=6) || (face>=9 && face<=12) || face==15;
        vec3 wn=lip ? normalize(receiverNormal+vec3(slope.x,0.,slope.y)) : normalize(vec3(slope.x,1.,slope.y));
        float path=waterProfile.x/max(.28,dot(view,wn));
        vec3 transmission=exp(-vec3(.53,.23,.16)*path);
        vec3 bottom=mix(vec3(.50,.46,.33),vec3(.32,.35,.25),tile==12?.76:.18);
        vec3 body=mix(vec3(.045,.23,.23),bottom,transmission);
        vec3 reflected=reflect(-view,wn);
        vec3 sky=mix(vec3(.28,.47,.68),vec3(.74,.80,.82),exp(-3.*max(reflected.y,0.)));
        float fresnel=.025+.975*pow(1.-max(0.,dot(view,wn)),5.);
        lit=mix(body*(.60+.40*shadow),sky,fresnel);
        float gloss=mix(110.,28.,smoothstep(32.,200.,horizontal));
        lit+=vec3(1.,.90,.70)*(lip?.08:1.)*(gloss/160.)*pow(max(0.,dot(reflected,Sun)),gloss)*shadow*strength;
        float flecks=mix(foamCells(st),foamCells(st2),blend);
        float foam=waterProfile.w*smoothstep(.24,.85,speed)*flecks
                   *(1.-smoothstep(.08,.48,length(fwidth(pos.xz))));
        lit=mix(lit,vec3(.74,.80,.76)*(.7+.3*shadow),foam*.68);
    }
    if(tile==11){
        float band=texel.b-texel.r;
        vec3 film=.5+.5*cos(6.283*(band*2.+(1.-nv)*.55+vec3(.17,.48,.81)));
        lit+=film*(.035+.19*abs(band)+.12*pow(1.-nv,2.));
    }
    if(face>0 && face<7 && all(equal(ivec3(floor(pos-n*.02)),ivec3(Hit)))){
        vec3 q=abs(fract(pos)-.5); float edge=max(min(q.x,q.y),max(min(q.x,q.z),min(q.y,q.z)));
        lit=mix(lit,vec3(1,.92,.59),0.37*smoothstep(.489,.5,edge));
    }
    // Fade the last visible band into the same horizon colour as the sky.
    lit=mix(lit,vec3(.76,.82,.84),smoothstep(.74*Range,Range,horizontal));
    color=vec4(lit*mix(vec3(.13,.17,.26),vec3(1.),Day),1.);
}
