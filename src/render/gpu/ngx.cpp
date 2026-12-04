// Optional Windows NGX backend. The four textures stay on the NVIDIA adapter.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <d3d11.h>
#include <gl/GL.h>
#include <wrl/client.h>
#include <filesystem>
#include <memory>
#include <nvsdk_ngx_helpers.h>
using Microsoft::WRL::ComPtr;
template<class T> static T proc(const char* name){return reinterpret_cast<T>(wglGetProcAddress(name));}
struct Bridge {
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<ID3D11Texture2D> textures[4];
    NVSDK_NGX_Parameter* params=nullptr;
    NVSDK_NGX_Handle* feature=nullptr;
    HANDLE interop=nullptr, objects[4]{};
    GLuint names[4]{};
    bool initialized=false;
    decltype(proc<HANDLE(WINAPI*)(void*)>("")) open=proc<HANDLE(WINAPI*)(void*)>("wglDXOpenDeviceNV");
    BOOL(WINAPI* close)(HANDLE)=proc<decltype(close)>("wglDXCloseDeviceNV");
    HANDLE(WINAPI* reg)(HANDLE,void*,GLuint,GLenum,GLenum)=proc<decltype(reg)>("wglDXRegisterObjectNV");
    BOOL(WINAPI* unreg)(HANDLE,HANDLE)=proc<decltype(unreg)>("wglDXUnregisterObjectNV");
    BOOL(WINAPI* lock)(HANDLE,GLint,HANDLE*)=proc<decltype(lock)>("wglDXLockObjectsNV");
    BOOL(WINAPI* unlock)(HANDLE,GLint,HANDLE*)=proc<decltype(unlock)>("wglDXUnlockObjectsNV");
    int w=0,h=0,ow=0,oh=0;
    void release(){
        if(feature){NVSDK_NGX_D3D11_ReleaseFeature(feature);feature=nullptr;}
        for(int i=0;i<4;++i){if(objects[i]){unreg(interop,objects[i]);objects[i]=nullptr;}textures[i].Reset();}
        glDeleteTextures(4,names);ZeroMemory(names,sizeof names);w=0;
    }
    ~Bridge(){release();if(params)NVSDK_NGX_D3D11_DestroyParameters(params);
        if(initialized)NVSDK_NGX_D3D11_Shutdown1(device.Get());if(interop)close(interop);}
};
extern "C" __declspec(dllexport) Bridge* mine_ngx_open(){
    auto b=std::make_unique<Bridge>();
    if(!b->open||!b->reg||!b->lock||!b->unlock||!b->unreg||!b->close)return nullptr;
    ComPtr<IDXGIFactory1> factory;
    if(FAILED(CreateDXGIFactory1(IID_PPV_ARGS(&factory))))return nullptr;
    for(UINT i=0;;++i){ComPtr<IDXGIAdapter1> adapter;if(factory->EnumAdapters1(i,&adapter)!=S_OK)break;
        DXGI_ADAPTER_DESC1 desc{};adapter->GetDesc1(&desc);if(desc.VendorId!=0x10de)continue;
        if(FAILED(D3D11CreateDevice(adapter.Get(),D3D_DRIVER_TYPE_UNKNOWN,nullptr,0,nullptr,0,D3D11_SDK_VERSION,&b->device,nullptr,&b->context)))continue;
        b->interop=b->open(b->device.Get());if(b->interop)break;b->device.Reset();b->context.Reset();}
    if(!b->interop)return nullptr;
    wchar_t temp[MAX_PATH]{};if(!GetTempPathW(MAX_PATH,temp))return nullptr;
    if(NVSDK_NGX_FAILED(NVSDK_NGX_D3D11_Init_with_ProjectID("e90d1227-d08b-49ab-92ae-d239a99cf6e4",NVSDK_NGX_ENGINE_TYPE_CUSTOM,"0.12.5",temp,b->device.Get())))return nullptr;
    b->initialized=true;int available=0;
    if(NVSDK_NGX_FAILED(NVSDK_NGX_D3D11_GetCapabilityParameters(&b->params)) ||
       NVSDK_NGX_FAILED(b->params->Get(NVSDK_NGX_Parameter_SuperSampling_Available,&available)) || !available)return nullptr;
    return b.release();
}
extern "C" __declspec(dllexport) bool mine_ngx_begin(Bridge* b,int w,int h,int ow,int oh,GLuint* names){
    if(w!=b->w || h!=b->h || ow!=b->ow || oh!=b->oh){
        b->release();glGenTextures(4,b->names);
        DXGI_FORMAT formats[]={DXGI_FORMAT_R16G16B16A16_FLOAT,DXGI_FORMAT_R32_FLOAT,DXGI_FORMAT_R16G16_FLOAT,DXGI_FORMAT_R16G16B16A16_FLOAT};
        for(int i=0;i<4;++i){
            D3D11_TEXTURE2D_DESC d{};d.Width=i==3?ow:w;d.Height=i==3?oh:h;d.ArraySize=d.MipLevels=d.SampleDesc.Count=1;
            d.Format=formats[i];d.BindFlags=D3D11_BIND_SHADER_RESOURCE|D3D11_BIND_UNORDERED_ACCESS|D3D11_BIND_RENDER_TARGET;
            if(FAILED(b->device->CreateTexture2D(&d,nullptr,&b->textures[i])))return false;
            b->objects[i]=b->reg(b->interop,b->textures[i].Get(),b->names[i],GL_TEXTURE_2D,1);
            if(!b->objects[i])return false;
        }
        NVSDK_NGX_DLSS_Create_Params p{};p.Feature.InWidth=w;p.Feature.InHeight=h;p.Feature.InTargetWidth=ow;p.Feature.InTargetHeight=oh;
        p.Feature.InPerfQualityValue=NVSDK_NGX_PerfQuality_Value_MaxQuality;
        p.InFeatureCreateFlags=NVSDK_NGX_DLSS_Feature_Flags_MVLowRes|NVSDK_NGX_DLSS_Feature_Flags_MVJittered|NVSDK_NGX_DLSS_Feature_Flags_DoSharpening;
        if(NVSDK_NGX_FAILED(NGX_D3D11_CREATE_DLSS_EXT(b->context.Get(),&b->feature,b->params,&p)))return false;
        b->w=w;b->h=h;b->ow=ow;b->oh=oh;
    }
    memcpy(names,b->names,sizeof b->names);return b->lock(b->interop,3,b->objects)!=FALSE;
}
extern "C" __declspec(dllexport) bool mine_ngx_run(Bridge* b,float x,float y,bool reset){
    if(!b->unlock(b->interop,3,b->objects))return false;
    NVSDK_NGX_D3D11_DLSS_Eval_Params p{};p.Feature.pInColor=b->textures[0].Get();p.pInDepth=b->textures[1].Get();p.pInMotionVectors=b->textures[2].Get();p.Feature.pInOutput=b->textures[3].Get();
    p.InRenderSubrectDimensions.Width=b->w;p.InRenderSubrectDimensions.Height=b->h;p.InJitterOffsetX=x;p.InJitterOffsetY=y;p.InReset=reset;p.InMVScaleX=p.InMVScaleY=1;
    if(NVSDK_NGX_FAILED(NGX_D3D11_EVALUATE_DLSS_EXT(b->context.Get(),b->feature,b->params,&p)))return false;
    b->context->Flush();return b->lock(b->interop,1,b->objects+3)!=FALSE;
}
extern "C" __declspec(dllexport) void mine_ngx_end(Bridge* b){b->unlock(b->interop,1,b->objects+3);}
extern "C" __declspec(dllexport) void mine_ngx_close(Bridge* b){delete b;}
