// FidelityFX temporal upscaling on the GL adapter. The shared resources never
// leave the GPU.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include "../vendor/fidelityfx/dx12/ffx_api_dx12.h"
#include "../vendor/fidelityfx/ffx_upscale.h"
#include <array>
#include <cstdio>
#include <cstdlib>
#include <gl/GL.h>
#include <memory>
#include <vector>
#include <windows.h>
#include <wrl/client.h>

using Microsoft::WRL::ComPtr;
template <class T> static T proc(const char *n) {
  return reinterpret_cast<T>(wglGetProcAddress(n));
}
struct Shared {
  GLuint texture = 0, memory = 0;
  HANDLE handle = nullptr;
  ComPtr<ID3D12Resource> resource;
};
struct Upscaler {
  HMODULE dll = nullptr;
  PfnFfxQuery query = nullptr;
  PfnFfxCreateContext create = nullptr;
  PfnFfxDestroyContext destroy = nullptr;
  PfnFfxDispatch dispatch = nullptr;
  ffxContext context = nullptr;
  ffxOverrideVersion version{};
  ffxCreateBackendDX12Desc backend{};
  ffxCreateContextDescUpscale desc{};
  ComPtr<ID3D12Device> device;
  ComPtr<ID3D12CommandQueue> queue;
  struct Frame {
    ComPtr<ID3D12CommandAllocator> alloc;
    UINT64 complete = 0;
  };
  std::array<Frame, 3> frames;
  size_t frameIndex = 0;
  GLuint inputsReady = 0, outputReady = 0;
  // The GL driver may open the imported Win32 handles on first signal/wait.
  HANDLE inputHandle = nullptr, outputHandle = nullptr;
  ComPtr<ID3D12Fence> inputFence;
  bool checkedInputSignal = false;
  void(APIENTRY *genSem)(GLsizei, GLuint *) =
      proc<decltype(genSem)>("glGenSemaphoresEXT");
  void(APIENTRY *delSem)(GLsizei, const GLuint *) =
      proc<decltype(delSem)>("glDeleteSemaphoresEXT");
  void(APIENTRY *importSem)(GLuint, GLenum, HANDLE) =
      proc<decltype(importSem)>("glImportSemaphoreWin32HandleEXT");
  void(APIENTRY *value)(GLuint, GLenum, const UINT64 *) =
      proc<decltype(value)>("glSemaphoreParameterui64vEXT");
  using Barrier = void(APIENTRY *)(GLuint, GLuint, const GLuint *, GLuint,
                                   const GLuint *, const GLenum *);
  Barrier signal = proc<Barrier>("glSignalSemaphoreEXT"),
          wait = proc<Barrier>("glWaitSemaphoreEXT");
  ComPtr<ID3D12GraphicsCommandList> list;
  ComPtr<ID3D12Fence> fence;
  UINT64 submitted = 0;
  int major = 0;
  std::array<Shared, 4> shared;
  void(APIENTRY *newMemory)(GLsizei, GLuint *) =
      proc<decltype(newMemory)>("glCreateMemoryObjectsEXT");
  void(APIENTRY *freeMemory)(GLsizei, const GLuint *) =
      proc<decltype(freeMemory)>("glDeleteMemoryObjectsEXT");
  void(APIENTRY *parameter)(GLuint, GLenum, const GLint *) =
      proc<decltype(parameter)>("glMemoryObjectParameterivEXT");
  void(APIENTRY *import)(GLuint, UINT64, GLenum, void *) =
      proc<decltype(import)>("glImportMemoryWin32HandleEXT");
  void(APIENTRY *storage)(GLenum, GLsizei, GLenum, GLsizei, GLsizei, GLuint,
                          UINT64) =
      proc<decltype(storage)>("glTexStorageMem2DEXT");
  void(APIENTRY *getBytes)(GLenum, unsigned char *) =
      proc<decltype(getBytes)>("glGetUnsignedBytevEXT");
  bool init(const wchar_t *path, int mode, bool gpuSync) {
    if (!newMemory || !freeMemory || !parameter || !import || !storage ||
        !getBytes)
      return false;
    dll = LoadLibraryExW(path, nullptr,
                         LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
                             LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!dll)
      return false;
    query = (PfnFfxQuery)GetProcAddress(dll, "ffxQuery");
    create = (PfnFfxCreateContext)GetProcAddress(dll, "ffxCreateContext");
    destroy = (PfnFfxDestroyContext)GetProcAddress(dll, "ffxDestroyContext");
    dispatch = (PfnFfxDispatch)GetProcAddress(dll, "ffxDispatch");
    if (!query || !create || !destroy || !dispatch)
      return false;
    LUID luid{};
    getBytes(0x9599,
             reinterpret_cast<unsigned char *>(&luid)); // GL_DEVICE_LUID_EXT
    ComPtr<IDXGIFactory4> factory;
    ComPtr<IDXGIAdapter1> adapter;
    if (FAILED(CreateDXGIFactory1(IID_PPV_ARGS(&factory))) ||
        FAILED(factory->EnumAdapterByLuid(luid, IID_PPV_ARGS(&adapter))) ||
        FAILED(D3D12CreateDevice(adapter.Get(), D3D_FEATURE_LEVEL_12_0,
                                 IID_PPV_ARGS(&device))))
      return false;
    uint64_t count = 0;
    ffxQueryDescGetVersions q{{FFX_API_QUERY_DESC_TYPE_GET_VERSIONS},
                              FFX_API_CREATE_CONTEXT_DESC_TYPE_UPSCALE,
                              device.Get(),
                              &count};
    if (query(nullptr, &q.header) || !count)
      return false;
    std::vector<uint64_t> ids(count);
    std::vector<const char *> names(count);
    q.versionIds = ids.data();
    q.versionNames = names.data();
    if (query(nullptr, &q.header))
      return false;
    for (size_t i = 0; i < count; i++) {
      if (names[i] && std::atoi(names[i]) == mode) {
        version = {{FFX_API_DESC_TYPE_OVERRIDE_VERSION}, ids[i]};
        major = mode;
        break;
      }
    }
    if (!major)
      return false;
    D3D12_COMMAND_QUEUE_DESC queueDesc{};
    for (auto &frame : frames)
      if (FAILED(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,
                                                IID_PPV_ARGS(&frame.alloc))))
        return false;
    if (FAILED(device->CreateCommandQueue(&queueDesc, IID_PPV_ARGS(&queue))) ||
        FAILED(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT,
                                         frames[0].alloc.Get(), nullptr,
                                         IID_PPV_ARGS(&list))) ||
        FAILED(list->Close()))
      return false;
    if (gpuSync && genSem && delSem && importSem && value && signal && wait) {
      inputsReady = importFence(inputFence, inputHandle);
      outputReady = importFence(fence, outputHandle);
    }
    if (!fence && FAILED(device->CreateFence(0, D3D12_FENCE_FLAG_NONE,
                                             IID_PPV_ARGS(&fence))))
      return false;
    backend = {{FFX_API_CREATE_CONTEXT_DESC_TYPE_BACKEND_DX12, &version.header},
               device.Get()};
    return true;
  }
  GLuint importFence(ComPtr<ID3D12Fence> &sharedFence, HANDLE &handle) {
    if (FAILED(device->CreateFence(0, D3D12_FENCE_FLAG_SHARED,
                                   IID_PPV_ARGS(&sharedFence))))
      return 0;
    if (FAILED(device->CreateSharedHandle(sharedFence.Get(), nullptr,
                                          GENERIC_ALL, nullptr, &handle)))
      return 0;
    while (glGetError() != GL_NO_ERROR) {
    }
    GLuint sem = 0;
    genSem(1, &sem);
    importSem(sem, 0x9594 /* HANDLE_TYPE_D3D12_FENCE_EXT */, handle);
    if (glGetError() != GL_NO_ERROR) {
      delSem(1, &sem);
      return 0;
    }
    return sem;
  }
  void release() {
    if (fence && fence->GetCompletedValue() < submitted)
      fence->SetEventOnCompletion(submitted, nullptr);
    if (context) {
      destroy(&context, nullptr);
      context = nullptr;
    }
    for (auto &s : shared) {
      if (s.texture)
        glDeleteTextures(1, &s.texture);
      if (s.memory)
        freeMemory(1, &s.memory);
      if (s.handle)
        CloseHandle(s.handle);
      s = {};
    }
  }
  ~Upscaler() {
    if (context)
      glFinish();
    release();
    if (inputsReady)
      delSem(1, &inputsReady);
    if (outputReady)
      delSem(1, &outputReady);
    if (inputHandle)
      CloseHandle(inputHandle);
    if (outputHandle)
      CloseHandle(outputHandle);
    if (dll)
      FreeLibrary(dll);
  }
  bool texture(Shared &s, UINT w, UINT h, DXGI_FORMAT fmt, GLenum internal) {
    D3D12_HEAP_PROPERTIES heap{};
    heap.Type = D3D12_HEAP_TYPE_DEFAULT;
    heap.CreationNodeMask = heap.VisibleNodeMask = 1;
    D3D12_RESOURCE_DESC r{};
    r.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
    r.Width = w;
    r.Height = h;
    r.DepthOrArraySize = r.MipLevels = r.SampleDesc.Count = 1;
    r.Format = fmt;
    r.Flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS |
              D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS |
              D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
    if (FAILED(device->CreateCommittedResource(
            &heap, D3D12_HEAP_FLAG_SHARED, &r, D3D12_RESOURCE_STATE_COMMON,
            nullptr, IID_PPV_ARGS(&s.resource))))
      return false;
    HANDLE handle = nullptr;
    if (FAILED(device->CreateSharedHandle(s.resource.Get(), nullptr,
                                          GENERIC_ALL, nullptr, &handle)))
      return false;
    while (glGetError() != GL_NO_ERROR) {
    }
    newMemory(1, &s.memory);
    GLint dedicated = GL_TRUE;
    parameter(s.memory, 0x9581, &dedicated);
    import(s.memory, device->GetResourceAllocationInfo(0, 1, &r).SizeInBytes,
           0x958A, handle);
    s.handle = handle;
    glGenTextures(1, &s.texture);
    glBindTexture(GL_TEXTURE_2D, s.texture);
    storage(GL_TEXTURE_2D, 1, internal, w, h, s.memory, 0);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S,
                    0x812F /* CLAMP_TO_EDGE */);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, 0x812F);
    return glGetError() == GL_NO_ERROR;
  }
  bool prepare(UINT w, UINT h, UINT ow, UINT oh, GLuint *ids) {
    if (!context || desc.maxRenderSize.width != w ||
        desc.maxRenderSize.height != h || desc.maxUpscaleSize.width != ow ||
        desc.maxUpscaleSize.height != oh) {
      glFinish();
      release();
      desc = {{FFX_API_CREATE_CONTEXT_DESC_TYPE_UPSCALE, &backend.header},
              FFX_UPSCALE_ENABLE_MOTION_VECTORS_JITTER_CANCELLATION |
                  FFX_UPSCALE_ENABLE_AUTO_EXPOSURE,
              {w, h},
              {ow, oh}};
      if (create(&context, &desc.header, nullptr))
        return false;
      if (!texture(shared[0], w, h, DXGI_FORMAT_R16G16B16A16_FLOAT, 0x881A) ||
          !texture(shared[1], w, h, DXGI_FORMAT_R32_FLOAT, 0x822E) ||
          !texture(shared[2], w, h, DXGI_FORMAT_R16G16_FLOAT, 0x822F) ||
          !texture(shared[3], ow, oh, DXGI_FORMAT_R16G16B16A16_FLOAT, 0x881A))
        return false;
      std::fprintf(stderr, "MINE: FSR %d active %ux%u -> %ux%u (%s sync)\n",
                   major, w, h, ow, oh, outputReady ? "shared fence" : "CPU");
    }
    for (int i = 0; i < 4; i++)
      ids[i] = shared[i].texture;
    return true;
  }
  bool run(float x, float y, float ms, float farPlane, float fov, bool reset) {
    auto &frame = frames[frameIndex];
    if (frame.complete > fence->GetCompletedValue() &&
        FAILED(fence->SetEventOnCompletion(frame.complete, nullptr)))
      return false;
    if (FAILED(frame.alloc->Reset()) ||
        FAILED(list->Reset(frame.alloc.Get(), nullptr)))
      return false;
    auto ref = [&](size_t i) {
      return ffxApiGetResourceDX12(shared[i].resource.Get(),
                                   FFX_API_RESOURCE_STATE_COMMON);
    };
    ffxDispatchDescUpscale d{};
    d.header.type = FFX_API_DISPATCH_DESC_TYPE_UPSCALE;
    d.commandList = list.Get();
    d.color = ref(0);
    d.depth = ref(1);
    d.motionVectors = ref(2);
    d.output = ref(3);
    d.jitterOffset = {x, y};
    d.motionVectorScale = {1, 1};
    d.renderSize = desc.maxRenderSize;
    d.upscaleSize = desc.maxUpscaleSize;
    d.enableSharpening = true;
    d.sharpness = .22f;
    d.frameTimeDelta = ms;
    d.preExposure = 1;
    d.reset = reset;
    d.cameraNear = .08f;
    d.cameraFar = farPlane;
    d.cameraFovAngleVertical = fov;
    d.viewSpaceToMetersFactor = 1;
    if (dispatch(&context, &d.header) || FAILED(list->Close()))
      return false;
    GLuint textures[4];
    const GLenum general = 0x958D; // GL_LAYOUT_GENERAL_EXT / COMMON
    const GLenum layouts[4] = {general, general, general, general};
    for (size_t i = 0; i < shared.size(); ++i)
      textures[i] = shared[i].texture;
    UINT64 next = submitted + 1;
    if (inputsReady) {
      value(inputsReady, 0x9595 /* D3D12_FENCE_VALUE_EXT */, &next);
      signal(inputsReady, 0, nullptr, 4, textures, layouts);
      glFlush();
      // Some ICDs import a fence but do not signal it from GL. Verify the
      // first submission before inserting an otherwise unbounded queue wait.
      bool signalOk = glGetError() == GL_NO_ERROR;
      if (signalOk && !checkedInputSignal) {
        glFinish();
        checkedInputSignal = true;
        signalOk = inputFence->GetCompletedValue() == next;
      }
      if (!signalOk) {
        delSem(1, &inputsReady);
        inputsReady = 0;
        std::fprintf(
            stderr, "MINE: FSR input fence unavailable, using GL completion\n");
      }
    }
    if (inputsReady) {
      if (FAILED(queue->Wait(inputFence.Get(), next)))
        return false;
    } else {
      glFinish();
    }
    ID3D12CommandList *work[] = {list.Get()};
    queue->ExecuteCommandLists(1, work);
    if (FAILED(queue->Signal(fence.Get(), next)))
      return false;
    frame.complete = submitted = next;
    frameIndex = (frameIndex + 1) % frames.size();
    if (outputReady) {
      value(outputReady, 0x9595, &next);
      wait(outputReady, 0, nullptr, 4, textures, layouts);
      if (glGetError() == GL_NO_ERROR)
        return true;
      delSem(1, &outputReady);
      outputReady = 0;
      std::fprintf(stderr,
                   "MINE: FSR output fence unavailable, using CPU wait\n");
    }
    return SUCCEEDED(fence->SetEventOnCompletion(next, nullptr));
  }
};
extern "C" Upscaler *mine_fsr_open(const wchar_t *path, int mode,
                                   bool gpuSync) {
  auto p = std::make_unique<Upscaler>();
  return p->init(path, mode, gpuSync) ? p.release() : nullptr;
}
extern "C" bool mine_fsr_prepare(Upscaler *p, int w, int h, int ow, int oh,
                                 GLuint *ids) {
  return p->prepare(w, h, ow, oh, ids);
}
extern "C" bool mine_fsr_run(Upscaler *p, float x, float y, float ms,
                             float farPlane, float fov, bool reset) {
  return p->run(x, y, ms, farPlane, fov, reset);
}
extern "C" void mine_fsr_close(Upscaler *p) { delete p; }
