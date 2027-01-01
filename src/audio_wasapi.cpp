// Shared-mode render endpoint loopback -> quad output. No default-device selection,
// system volume changes, disk recording, microphone or driver management here.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <mmdeviceapi.h>
#include <audioclient.h>
#include <mmreg.h>
#include <initguid.h>
#include <functiondiscoverykeys_devpkey.h>
#include <vector>
#include <cfgmgr32.h>
#include <wrl/client.h>
#include <cwchar>
#include <cwctype>
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstring>
#include <cmath>
#include <memory>
#include <new>
#include <string>

#pragma comment(lib,"ole32.lib")
#pragma comment(lib,"uuid.lib")
#pragma comment(lib,"cfgmgr32.lib")
using Microsoft::WRL::ComPtr;
struct Format {
    WAVEFORMATEX *wave=nullptr;
    unsigned bytes=0, valid=0;
    bool floating=false;
    DWORD mask=0;
    ~Format(){CoTaskMemFree(wave);}
    HRESULT load(IAudioClient *c) {
        HRESULT h=c->GetMixFormat(&wave); if(FAILED(h)) return h;
        if(!wave || !wave->nChannels || wave->nChannels>32 ||
           wave->nSamplesPerSec<8000 || wave->nSamplesPerSec>192000) return AUDCLNT_E_UNSUPPORTED_FORMAT;
        auto tag=wave->wFormatTag; valid=wave->wBitsPerSample;
        if(tag==WAVE_FORMAT_EXTENSIBLE) {
            if(wave->cbSize<22)return AUDCLNT_E_UNSUPPORTED_FORMAT;
            auto ext=reinterpret_cast<const WAVEFORMATEXTENSIBLE*>(wave);
            static const GUID pcm={1,0,0x0010,{0x80,0,0,0xaa,0,0x38,0x9b,0x71}};
            static const GUID flt={3,0,0x0010,{0x80,0,0,0xaa,0,0x38,0x9b,0x71}};
            if(ext->SubFormat==pcm) tag=WAVE_FORMAT_PCM;
            else if(ext->SubFormat==flt) tag=WAVE_FORMAT_IEEE_FLOAT;
            else return AUDCLNT_E_UNSUPPORTED_FORMAT;
            valid=ext->Samples.wValidBitsPerSample; mask=ext->dwChannelMask;
        }
        bytes=wave->wBitsPerSample/8; floating=tag==WAVE_FORMAT_IEEE_FLOAT;
        if((!floating && tag!=WAVE_FORMAT_PCM) || !valid || valid>wave->wBitsPerSample ||
           (floating && (bytes!=4 || valid!=32)) || bytes<2 || bytes>4 ||
           wave->wBitsPerSample!=bytes*8 || wave->nBlockAlign!=wave->nChannels*bytes)
            return AUDCLNT_E_UNSUPPORTED_FORMAT;
        return S_OK;
    }
    bool quad()const {return wave && wave->nChannels==4 && mask==0x33;}
    float read(const BYTE *p) const {
        if(floating){float v; std::memcpy(&v,p,4);return std::isfinite(v)?v:0.f;}
        // WAVEFORMATEXTENSIBLE valid PCM bits are left-aligned in the container.
        uint32_t raw=0;std::memcpy(&raw,p,bytes); raw<<=(4-bytes)*8;
        int32_t value;std::memcpy(&value,&raw,4);return float(double(value)/2147483648.0);
    }
    void write(BYTE *p,float v)const {
        v=std::max(-0.95f,std::min(0.95f,v));
        if(floating){std::memcpy(p,&v,4);return;}
        const int64_t sample=static_cast<int64_t>(double(v)*double(uint64_t(1)<<(valid-1)));
        uint32_t raw=uint32_t(sample)<<(bytes*8-valid);
        std::memcpy(p,&raw,bytes);
    }
};
struct CoScope{
    HRESULT hr=CoInitializeEx(nullptr,COINIT_MULTITHREADED);
    ~CoScope(){if(SUCCEEDED(hr))CoUninitialize();}
};
static thread_local const char *stage="";
extern "C" const char* ks_ha_stage() noexcept{return stage;}
static HRESULT step(const char *s,HRESULT h){if(FAILED(h))stage=s;return h;}

static std::wstring prop(IPropertyStore *ps, REFPROPERTYKEY key) {
    PROPVARIANT v{};std::wstring out;
    if(SUCCEEDED(ps->GetValue(key,&v)) && v.vt==VT_LPWSTR && v.pwszVal)out=v.pwszVal;
    PropVariantClear(&v);return out;
}
static bool sony_id(std::wstring s){
    std::transform(s.begin(),s.end(),s.begin(),[](wchar_t c){return std::towupper(c);});
    if(s.rfind(L"USB\\VID_054C&PID_",0)!=0)return false;
    std::wstring product=s.substr(17,4);
    return (product==L"0CE6" || product==L"0DF2") && (s.size()==21 || s[21]==L'&' || s[21]==L'\\');
}
static bool on_pad_chain(const std::wstring &id) {
    if(id.empty())return false;
    DEVINST dn{};if(CM_Locate_DevNodeW(&dn,const_cast<wchar_t*>(id.c_str()),CM_LOCATE_DEVNODE_NORMAL)!=CR_SUCCESS)return false;
    for(unsigned i=0;i<14;i++) {
        wchar_t name[MAX_DEVICE_ID_LEN+1]{};
        if(CM_Get_Device_IDW(dn,name,MAX_DEVICE_ID_LEN,0)==CR_SUCCESS && sony_id(name))return true;
        DEVINST parent{};if(CM_Get_Parent(&parent,dn,0)!=CR_SUCCESS || parent==dn)break;dn=parent;
    }
    return false;
}
static bool present_sony_container(IPropertyStore *store){
    static const DEVPROPKEY key={{0x8c7ed206,0x3f8a,0x4827,{0xb3,0xab,0xae,0x9e,0x1f,0xae,0xfc,0x6c}},2};
    PROPVARIANT v{};GUID want{};
    if(FAILED(store->GetValue(PKEY_Device_ContainerId,&v)))return false;
    bool valid=v.vt==VT_CLSID && v.puuid; if(valid)want=*v.puuid;
    PropVariantClear(&v);if(!valid || want==GUID_NULL)return false;
    ULONG size=0;constexpr ULONG flags=CM_GETIDLIST_FILTER_ENUMERATOR|CM_GETIDLIST_FILTER_PRESENT;
    if(CM_Get_Device_ID_List_SizeW(&size,L"USB",flags)!=CR_SUCCESS||size<2||size>(1u<<20))return false;
    std::vector<wchar_t> ids(size);
    if(CM_Get_Device_ID_ListW(L"USB",ids.data(),size,flags)!=CR_SUCCESS)return false;
    for(const wchar_t *id=ids.data();*id;id+=std::wcslen(id)+1){
        if(!sony_id(id))continue;
        DEVINST dn{};if(CM_Locate_DevNodeW(&dn,const_cast<wchar_t*>(id),0)!=CR_SUCCESS)continue;
        DEVPROPTYPE ty=0;ULONG bytes=sizeof(GUID);GUID actual{};
        if(CM_Get_DevNode_PropertyW(dn,&key,&ty,reinterpret_cast<BYTE*>(&actual),&bytes,0)==CR_SUCCESS
            && ty==DEVPROP_TYPE_GUID && bytes==sizeof(GUID) && actual==want)return true;
    }return false;
}

static bool controller_label(std::wstring name){
    std::transform(name.begin(),name.end(),name.begin(),[](wchar_t c){return std::towlower(c);});
    return name.find(L"dualsense")!=std::wstring::npos || name.find(L"wireless controller")!=std::wstring::npos;
}
struct Description {std::wstring id,name;bool pad=false,quad=false,suspected=false;};
static HRESULT describe(IMMDevice *device,Description &out){
    LPWSTR raw=nullptr;HRESULT h=device->GetId(&raw);if(FAILED(h))return h;
    out.id=raw;CoTaskMemFree(raw);
    ComPtr<IPropertyStore> ps;h=device->OpenPropertyStore(STGM_READ,&ps);if(FAILED(h))return h;
    out.name=prop(ps.Get(),PKEY_Device_FriendlyName);if(out.name.empty())out.name=out.id;
    // Follow the actual MMDevice software devnode or hardware interface parent rather
    // than trusting a user-renamable endpoint or a surround speaker's channel count.
    out.pad=on_pad_chain(L"SWD\\MMDEVAPI\\"+out.id) || on_pad_chain(prop(ps.Get(),PKEY_Device_InstanceId)) || present_sony_container(ps.Get());
    // Unverified candidates are never offered as capture sources or HD outputs.
    out.suspected=controller_label(out.name)||controller_label(prop(ps.Get(),PKEY_DeviceInterface_FriendlyName));
    if(out.pad){ComPtr<IAudioClient> a;Format f;
        if(SUCCEEDED(device->Activate(__uuidof(IAudioClient),CLSCTX_INPROC_SERVER,nullptr,(void**)a.GetAddressOf()))
           && SUCCEEDED(f.load(a.Get())))out.quad=f.quad();
    }
    return S_OK;
}
using ListCb=void(__cdecl*)(void*,const wchar_t*,const wchar_t*,int);
extern "C" int32_t ks_ha_list(void *ctx,ListCb cb) noexcept {
    try{
        CoScope com;if(FAILED(com.hr))return step("Initialize COM",com.hr);
        ComPtr<IMMDeviceEnumerator> en;auto h=CoCreateInstance(__uuidof(MMDeviceEnumerator),nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&en));
        if(FAILED(h))return step("Audio enumerator",h);
        ComPtr<IMMDeviceCollection> devs;h=en->EnumAudioEndpoints(eRender,DEVICE_STATE_ACTIVE,&devs);if(FAILED(h))return step("List render endpoints",h);
        UINT count=0;h=devs->GetCount(&count);if(FAILED(h))return step("Endpoint count",h);
        for(UINT i=0;i<count;i++){ComPtr<IMMDevice> d;Description info;
            if(SUCCEEDED(devs->Item(i,&d)) && SUCCEEDED(describe(d.Get(),info)) && ((!info.pad&&!info.suspected) || info.quad))
                cb(ctx,info.id.c_str(),info.name.c_str(),int(info.pad));
        }return S_OK;
    }catch(...){return step("List devices",E_OUTOFMEMORY);}
}
struct Session {
    CoScope com;ComPtr<IAudioClient> src,out;
    ComPtr<IAudioCaptureClient> cap;ComPtr<IAudioRenderClient> render;
    Format sf,tf;UINT32 out_size=0;std::array<float,1024> left{},right{}; // <=512 stereo frames used per callback
    std::array<float,32> wl{},wr{};
    HANDLE ready=nullptr;bool fallback=false,src_started=false,out_started=false;
    ~Session(){if(out_started)out->Stop();if(src_started)src->Stop(); if(ready)CloseHandle(ready);}
    HRESULT open(const wchar_t *source,const wchar_t *target) {
#define CK(label,expr) do {HRESULT hr_=(expr);if(FAILED(hr_))return step(label,hr_);}while(0)
        CK("Initialize capture thread",com.hr);
        if(!source||!target||!*source||!*target||_wcsicmp(source,target)==0)return step("Choose distinct endpoints",E_INVALIDARG);
        ComPtr<IMMDeviceEnumerator> en;CK("Audio enumerator",CoCreateInstance(__uuidof(MMDeviceEnumerator),nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&en)));
        fallback=(std::wcscmp(target,L"rumble:selected")==0);
        ComPtr<IMMDevice> ds,dt;CK("Capture source is unavailable",en->GetDevice(source,&ds));if(!fallback){CK("Haptic output is unavailable",en->GetDevice(target,&dt));}
        Description s,t;CK("Verify source",describe(ds.Get(),s));if(!fallback){CK("Verify controller output",describe(dt.Get(),t));}
        auto is_render=[](IMMDevice *d){ComPtr<IMMEndpoint> ep;EDataFlow flow=eAll;return SUCCEEDED(d->QueryInterface(IID_PPV_ARGS(&ep)))&&SUCCEEDED(ep->GetDataFlow(&flow))&&flow==eRender;};
        if(s.pad||s.suspected||!is_render(ds.Get())||(!fallback && (!is_render(dt.Get())||!t.pad||!t.quad || s.id==t.id)))
            return step("Expected system playback -> verified quad DualSense (USB/vDS)",E_INVALIDARG);
        CK("Open source",ds->Activate(__uuidof(IAudioClient),CLSCTX_INPROC_SERVER,nullptr,(void**)src.GetAddressOf()));
        CK("Source PCM format",sf.load(src.Get()));
        if(!fallback){CK("Open controller",dt->Activate(__uuidof(IAudioClient),CLSCTX_INPROC_SERVER,nullptr,(void**)out.GetAddressOf()));
            CK("Controller PCM format",tf.load(out.Get()));if(!tf.quad())return step("Controller no longer quadraphonic",AUDCLNT_E_UNSUPPORTED_FORMAT);}
        // Downmix speaker positions only for tactile analysis. Mono duplicates to both.
        if(sf.wave->nChannels==1){wl[0]=1;wr[0]=1;}
        else if(!sf.mask){wl[0]=1;wr[1]=1;}
        else{unsigned j=0;
            for(unsigned bit=0;bit<32 && j<sf.wave->nChannels;bit++)if(sf.mask&(1u<<bit)){
                if(bit==0 || bit==4 || bit==6 || bit==9)wl[j]=bit==0?1.f:.5f;
                else if(bit==1 || bit==5 || bit==7 || bit==10)wr[j]=bit==1?1.f:.5f;
                else wl[j]=wr[j]=.5f;j++;
            }
        }
        CK("Initialize WASAPI loopback",src->Initialize(AUDCLNT_SHAREMODE_SHARED,AUDCLNT_STREAMFLAGS_LOOPBACK|(fallback?AUDCLNT_STREAMFLAGS_EVENTCALLBACK:0),300000,0,sf.wave,nullptr));
        ready=CreateEventW(nullptr,FALSE,FALSE,nullptr);if(!ready)return step("Create audio event",HRESULT_FROM_WIN32(GetLastError()));
        if(fallback){CK("Bind capture event",src->SetEventHandle(ready));CK("Capture interface",src->GetService(IID_PPV_ARGS(&cap)));
            CK("Start loopback",src->Start());src_started=true;return S_OK;}
        CK("Initialize quad renderer",out->Initialize(AUDCLNT_SHAREMODE_SHARED,AUDCLNT_STREAMFLAGS_EVENTCALLBACK,200000,0,tf.wave,nullptr));
        CK("Bind render event",out->SetEventHandle(ready));
        CK("Capture interface",src->GetService(IID_PPV_ARGS(&cap)));CK("Render interface",out->GetService(IID_PPV_ARGS(&render)));
        CK("Render buffer size",out->GetBufferSize(&out_size));
        BYTE *initial=nullptr;CK("Prime quad silence",render->GetBuffer(out_size,&initial));
        CK("Commit initial silence",render->ReleaseBuffer(out_size,AUDCLNT_BUFFERFLAGS_SILENT));
        CK("Start loopback",src->Start());src_started=true; CK("Start tactile output",out->Start());out_started=true;return S_OK;
    }
};
extern "C" int32_t ks_ha_open(const wchar_t *src,const wchar_t *out,void **handle,uint32_t *sr,uint32_t *tr,uint32_t *period) noexcept{
    try{
        auto sess=std::make_unique<Session>();HRESULT h=sess->open(src,out);if(FAILED(h))return h;
        *sr=sess->sf.wave->nSamplesPerSec;*tr=sess->fallback?200:sess->tf.wave->nSamplesPerSec;
        REFERENCE_TIME p=0,minp=0;
        *period=SUCCEEDED((sess->fallback?sess->src.Get():sess->out.Get())->GetDevicePeriod(&p,&minp)) ? uint32_t((p+9999)/10000) : 10;
        *handle=sess.release();return S_OK;
    }catch(...){return step("Open haptic route",E_OUTOFMEMORY);}
}
extern "C" void ks_ha_close(void *p) noexcept{delete static_cast<Session*>(p);}
using Push=void(__cdecl*)(void*,const float*,const float*,unsigned,int);
using Pull=void(__cdecl*)(void*,float*,float*,unsigned);
extern "C" int32_t ks_ha_pump(void *handle,void *ctx,Push push,Pull pull,uint32_t *padding) noexcept{
    auto& s=*static_cast<Session*>(handle);
    if(WaitForSingleObject(s.ready,12)==WAIT_FAILED)return step("Wait for render event",HRESULT_FROM_WIN32(GetLastError()));
    UINT32 packet=0;CK("Read source packet",s.cap->GetNextPacketSize(&packet));
    // Avoid monopolizing the render loop if Windows wakes us with a burst.
    for(int k=0;packet&&k<16;k++){
        BYTE *p=nullptr;UINT32 frames=0;DWORD flags=0;
        CK("Read loopback stream",s.cap->GetBuffer(&p,&frames,&flags,nullptr,nullptr));
        bool silent=(flags&AUDCLNT_BUFFERFLAGS_SILENT)!=0||!p;
        for(UINT32 i=0;i<frames;){
            const unsigned n=std::min<unsigned>(512,frames-i);
            for(unsigned j=0;j<n;j++){
                float l=0,r=0;if(!silent){const BYTE *f=p+size_t(i+j)*s.sf.wave->nBlockAlign;
                    for(unsigned c=0;c<s.sf.wave->nChannels;c++){float v=s.sf.read(f+c*s.sf.bytes);l+=s.wl[c]*v;r+=s.wr[c]*v;}
                }s.left[j]=l;s.right[j]=r;
            }
            push(ctx,s.left.data(),s.right.data(),n,(i==0 && (flags&AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY))?1:0);i+=n;
        }
        CK("Release capture packet",s.cap->ReleaseBuffer(frames));
        CK("Check next packet",s.cap->GetNextPacketSize(&packet));
    }
    if(s.fallback){*padding=0;return S_OK;}
    UINT32 pad=0;CK("Measure render queue",s.out->GetCurrentPadding(&pad));*padding=pad;
    if(pad>s.out_size)return step("Invalid render queue",E_UNEXPECTED);
    const auto count=s.out_size-pad;if(!count)return S_OK;
    BYTE *p=nullptr;CK("Acquire quad buffer",s.render->GetBuffer(count,&p));
    for(UINT32 i=0;i<count;){unsigned n=std::min<unsigned>(512,count-i);pull(ctx,s.left.data(),s.right.data(),n);
        for(unsigned j=0;j<n;j++){BYTE *dst=p+size_t(i+j)*s.tf.wave->nBlockAlign;
            // Guaranteed FL FR BL BR; keep both audible channels silent.
            std::memset(dst,0,2*s.tf.bytes);
            s.tf.write(dst+2*s.tf.bytes,s.left[j]);s.tf.write(dst+3*s.tf.bytes,s.right[j]);
        }i+=n;
    }*padding=count+pad;return step("Submit quad haptic buffer",s.render->ReleaseBuffer(count,0));
}
// Local synthetic probe: use the exact verified MMDevice endpoint, never the
// default device or the name-only legacy Windows mixer. No capture or mic.
// A friendly name or a globally unique-looking endpoint is not the selected
// device. Match its live physical Sony USB parent/container, including vDS.
struct ProbeOwner { std::wstring usb; GUID container{}; };
static ProbeOwner probe_owner(std::wstring id) {
    ProbeOwner owner;
    if(id.empty())return owner;
    DEVINST dn{}; if(CM_Locate_DevNodeW(&dn,id.data(),CM_LOCATE_DEVNODE_NORMAL)!=CR_SUCCESS)return owner;
    for(unsigned hop=0;hop<16;hop++){
        wchar_t name[MAX_DEVICE_ID_LEN+1]{};
        if(CM_Get_Device_IDW(dn,name,MAX_DEVICE_ID_LEN,0)==CR_SUCCESS && sony_id(name)){
            std::wstring upper=name;
            std::transform(upper.begin(),upper.end(),upper.begin(),[](wchar_t c){return std::towupper(c);});
            const auto end=upper.find(L'\\',4); // only inspect hardware ID, not USB serial
            if(upper.substr(0,end).find(L"&MI_")==std::wstring::npos){
                owner.usb=upper;
                static const DEVPROPKEY key={{0x8c7ed206,0x3f8a,0x4827,{0xb3,0xab,0xae,0x9e,0x1f,0xae,0xfc,0x6c}},2};
                GUID container{}; DEVPROPTYPE type=0; ULONG len=sizeof(container);
                if(CM_Get_DevNode_PropertyW(dn,&key,&type,reinterpret_cast<BYTE*>(&container),&len,0)==CR_SUCCESS &&
                   type==DEVPROP_TYPE_GUID && len==sizeof(container))owner.container=container;
                break;
            }
        }
        DEVINST next{};if(CM_Get_Parent(&next,dn,0)!=CR_SUCCESS||next==dn)break;dn=next;
    }
    return owner;
}
static ProbeOwner probe_hid_owner(const wchar_t *hid){
    std::wstring s=hid; const auto end=s.find(L"#{");
    if(s.rfind(L"\\\\?\\",0)!=0||end==std::wstring::npos||end<=4)return {};
    s=s.substr(4,end-4);std::replace(s.begin(),s.end(),L'#',L'\\');
    return probe_owner(s);
}
// Pure predicate shared by the live Windows lookup and simulated topology tests.
// A contradictory parent is stronger evidence than a shared container.
extern "C" int ks_probe_owner_match(const wchar_t *selected,const wchar_t *candidate,
                                    const GUID *expected,const GUID *found) noexcept {
    if(!selected||!*selected)return 0;
    if(candidate&&*candidate)return std::wcscmp(selected,candidate)==0;
    static const GUID system_container={0,0,0,{0xff,0xff,0xff,0xff,0xff,0xff,0xff,0xff}};
    return expected&&found&&*expected!=GUID_NULL&&*expected!=system_container&&*expected==*found;
}
static bool same_probe_owner(IMMDevice *device,const Description &desc,const ProbeOwner &owner) {
    if(owner.usb.empty())return false;
    auto ancestor=probe_owner(L"SWD\\MMDEVAPI\\"+desc.id);
    if(!ancestor.usb.empty())return ks_probe_owner_match(owner.usb.c_str(),ancestor.usb.c_str(),nullptr,nullptr)!=0;
    ComPtr<IPropertyStore> ps;if(FAILED(device->OpenPropertyStore(STGM_READ,&ps)))return false;
    ancestor=probe_owner(prop(ps.Get(),PKEY_Device_InstanceId));
    if(!ancestor.usb.empty())return ks_probe_owner_match(owner.usb.c_str(),ancestor.usb.c_str(),nullptr,nullptr)!=0;
    PROPVARIANT v{};const auto hr=ps->GetValue(PKEY_Device_ContainerId,&v);
    const bool same=SUCCEEDED(hr)&&v.vt==VT_CLSID&&ks_probe_owner_match(owner.usb.c_str(),nullptr,&owner.container,v.puuid)!=0;
    PropVariantClear(&v);return same;
}
extern "C" int32_t ks_hd_pcm_probe(const int16_t *pcm,uint32_t frames,int speaker,const wchar_t *hid_path) noexcept{
    try{
        if(!pcm||frames==0||frames>96000)return step("Invalid HD probe data",E_INVALIDARG);
        CoScope com;CK("Initialize probe COM",com.hr);
        ComPtr<IMMDeviceEnumerator> en;CK("Probe enumerator",CoCreateInstance(__uuidof(MMDeviceEnumerator),nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&en)));
        // USBIP may already be attached while Windows is still publishing the
        // AudioEndpoint collection. Retry only discovery, before any samples.
        const auto timeout=GetTickCount64()+(hid_path?1800:0);
        ComPtr<IMMDevice> target;
        const ProbeOwner initial=hid_path?probe_hid_owner(hid_path):ProbeOwner{};
        if(hid_path&&initial.usb.empty())return step("Selected USB controller is unavailable",HRESULT_FROM_WIN32(ERROR_NOT_FOUND));
        for(;;){
            if(hid_path&&probe_hid_owner(hid_path).usb!=initial.usb)
                return step("Selected USB controller changed",HRESULT_FROM_WIN32(ERROR_DEVICE_NOT_CONNECTED));
            ComPtr<IMMDeviceCollection> devices;CK("List playback endpoints",en->EnumAudioEndpoints(eRender,DEVICE_STATE_ACTIVE,&devices));
            UINT count=0;CK("Count playback endpoints",devices->GetCount(&count));
            for(UINT i=0;i<count;i++){
                ComPtr<IMMDevice> d;Description info;
                if(SUCCEEDED(devices->Item(i,&d))&&SUCCEEDED(describe(d.Get(),info))&&info.pad&&info.quad&&
                   (!hid_path||same_probe_owner(d.Get(),info,initial))){
                    if(target)return step("Ambiguous quad output for USB controller",E_INVALIDARG);
                    target=d;
                }
            }
            if(target||GetTickCount64()>=timeout)break;
            Sleep(150);
        }
        if(!target)return step("No verified active four-channel DualSense playback endpoint (USB/vDS)",HRESULT_FROM_WIN32(ERROR_NOT_FOUND));
        ComPtr<IAudioClient> device;CK("Activate quad probe endpoint",target->Activate(__uuidof(IAudioClient),CLSCTX_INPROC_SERVER,nullptr,(void**)device.GetAddressOf()));
        Format f;CK("Quad probe mix format",f.load(device.Get()));
        if(!f.quad())return step("Probe output is not FL/FR/BL/BR quad",AUDCLNT_E_UNSUPPORTED_FORMAT);
        CK("Initialize quad probe",device->Initialize(AUDCLNT_SHAREMODE_SHARED,AUDCLNT_STREAMFLAGS_EVENTCALLBACK,300000,0,f.wave,nullptr));
        struct Event{HANDLE h=CreateEventW(nullptr,FALSE,FALSE,nullptr);~Event(){if(h)CloseHandle(h);}} event;
        if(!event.h)return step("Create probe event",HRESULT_FROM_WIN32(GetLastError()));
        CK("Bind probe event",device->SetEventHandle(event.h));
        ComPtr<IAudioRenderClient> render;CK("Get quad probe renderer",device->GetService(IID_PPV_ARGS(&render)));
        UINT32 size=0;CK("Quad probe buffer size",device->GetBufferSize(&size));
        const uint64_t total=(uint64_t(frames)*f.wave->nSamplesPerSec+47999)/48000;
        uint64_t offset=0;
        auto fill=[&](UINT32 n)->HRESULT{
            if(!n)return S_OK;BYTE *p=nullptr;auto hr=render->GetBuffer(n,&p);if(FAILED(hr))return step("Get probe buffer",hr);
            for(UINT32 i=0;i<n;i++,offset++){
                BYTE *dst=p+size_t(i)*f.wave->nBlockAlign;std::memset(dst,0,f.wave->nBlockAlign);
                const uint64_t pos=offset*48000/f.wave->nSamplesPerSec;
                if(pos<frames){
                    const unsigned first=speaker?0:2;
                    for(unsigned k=first;k<first+2;k++)f.write(dst+k*f.bytes,float(pcm[pos*4+k])/32768.f);
                }
            }return step("Submit probe buffer",render->ReleaseBuffer(n,0));
        };
        CK("Prime probe",fill(UINT32(std::min<uint64_t>(size,total))));
        struct Active{IAudioClient *c;bool on=false;~Active(){if(on)c->Stop();}} active{device.Get()};
        CK("Start quad probe",device->Start());active.on=true;
        const auto deadline=GetTickCount64()+5000;
        for(;;){
            if(GetTickCount64()>=deadline)return step("Quad probe timed out",HRESULT_FROM_WIN32(ERROR_TIMEOUT));
            if(WaitForSingleObject(event.h,40)==WAIT_FAILED)return step("Wait for probe event",HRESULT_FROM_WIN32(GetLastError()));
            UINT32 pad=0;CK("Read probe padding",device->GetCurrentPadding(&pad));
            if(pad>size)return step("Invalid probe buffer",E_UNEXPECTED);
            if(offset>=total){if(!pad)return S_OK;continue;}
            CK("Render probe",fill(UINT32(std::min<uint64_t>(size-pad,total-offset))));
        }
    }catch(...){return step("Quad probe",E_OUTOFMEMORY);}
}
