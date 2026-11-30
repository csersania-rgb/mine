#version 430 core
layout(binding=4) uniform sampler2DArray Albedo;
in vec2 uv;flat in int tile;
in vec3 local;flat in int face;
uniform vec3 Eye; uniform float TerrainRange;
void main(){
 float distanceXZ=length((local-Eye).xz);
 if((face==7 && distanceXZ<140.) || (face<7 && TerrainRange>160. && distanceXZ>=140.))discard;
 if((tile==56||tile==55||tile==7)&&texture(Albedo,vec3(uv,tile)).a<0.45)discard;}
