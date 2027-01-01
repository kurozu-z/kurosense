// Rebuild the static GPU buffers from the official, user-downloaded GLB (Node.js + Windows PowerShell).
// Usage: node convert-dualsense.cjs path/to/playstation_5_dualsense.glb path/to/assets/dualsense
const fs=require('node:fs'),path=require('node:path'),cp=require('node:child_process'),os=require('node:os');
const src=process.argv[2],dst=process.argv[3];const b=fs.readFileSync(src),jslen=b.readUInt32LE(12),j=JSON.parse(b.toString('utf8',20,20+jslen));const base=28+jslen;
if(b.toString('utf8',0,4)!=='glTF'||b.readUInt32LE(4)!==2||j.asset.extras.source!=='https://sketchfab.com/3d-models/playstation-5-dualsense-878c1f882808477ab81c2fe86d5a3936'||j.meshes.length!==3||j.textures.length!==10)throw Error('Unexpected asset');
fs.mkdirSync(dst,{recursive:true});const privateDir=fs.mkdtempSync(path.join(os.tmpdir(),'ks-model-')), raw=[];
const vertex=[],index=[];let n=0;const meta=[];
function acc(idx){
 const a=j.accessors[idx],v=j.bufferViews[a.bufferView],dim={VEC2:2,VEC3:3,VEC4:4,SCALAR:1}[a.type],o=base+(v.byteOffset||0)+(a.byteOffset||0),s=v.byteStride||dim*4;
 if(![5125,5126].includes(a.componentType)) throw Error('component');
 return {count:a.count,get(i){return Array.from({length:dim},(_,k)=>a.componentType===5126?b.readFloatLE(o+s*i+4*k):b.readUInt32LE(o+s*i+4*k));}};
}
for(const m of j.meshes){let q=m.primitives[0],at=q.attributes,p=acc(at.POSITION),nn=acc(at.NORMAL),t=acc(at.TANGENT),uv=acc(at.TEXCOORD_0),ix=acc(q.indices);
 for(let i=0;i<p.count;i++){for(const e of [p,nn,t]){const [x,y,z,w]=e.get(i);vertex.push(x,z,-y);if(e===t)vertex.push(w);}vertex.push(...uv.get(i));}
 meta.push({count:ix.count,offset:index.length*4});
 for(let i=0;i<ix.count;i++){const k=ix.get(i)[0];if(k>=p.count)throw Error('index');index.push(n+k);} n+=p.count;
}
const vb=Buffer.alloc(vertex.length*4);vertex.forEach((x,i)=>vb.writeFloatLE(x,i*4));fs.writeFileSync(path.join(dst,'vertices.bin'),vb);
const ib=Buffer.alloc(index.length*4);index.forEach((x,i)=>ib.writeUInt32LE(x,i*4));fs.writeFileSync(path.join(dst,'indices.bin'),ib);
const sizes={base:1024,normal:768,mr:512,emit:512};
for(let m=0;m<3;m++){const mat=j.materials[m],maps={base:mat.pbrMetallicRoughness.baseColorTexture,normal:mat.normalTexture,mr:mat.pbrMetallicRoughness.metallicRoughnessTexture,emit:mat.emissiveTexture};
 for(const [tag,k] of Object.entries(maps)){if(!k)continue;const im=j.images[j.textures[k.index].source],bv=j.bufferViews[im.bufferView],original=path.join(privateDir,m+'-'+tag+(im.mimeType==='image/png'?'.png':'.jpg'));
 fs.writeFileSync(original,b.subarray(base+bv.byteOffset,base+bv.byteOffset+bv.byteLength));raw.push({src:original,dst:path.join(path.resolve(dst),m+'-'+tag+'.png'),size:sizes[tag]});}}
const script=`$ErrorActionPreference='Stop';Add-Type -AssemblyName System.Drawing;foreach($o in ((Get-Content -LiteralPath $env:KS_TEX_LIST -Raw)|ConvertFrom-Json)){$img=[Drawing.Image]::FromFile($o.src);$bmp=New-Object Drawing.Bitmap ([int]$o.size),([int]$o.size),([Drawing.Imaging.PixelFormat]::Format32bppArgb);$g=[Drawing.Graphics]::FromImage($bmp);$g.CompositingMode=[Drawing.Drawing2D.CompositingMode]::SourceCopy;$g.InterpolationMode=[Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic;$g.PixelOffsetMode=[Drawing.Drawing2D.PixelOffsetMode]::HighQuality;$g.DrawImage($img,0,0,$o.size,$o.size);$bmp.Save($o.dst,[Drawing.Imaging.ImageFormat]::Png);$g.Dispose();$img.Dispose();$bmp.Dispose()}`;
const list=path.join(privateDir,'list.json');fs.writeFileSync(list,JSON.stringify(raw));cp.execFileSync('powershell.exe',['-NoProfile','-EncodedCommand',Buffer.from(script,'utf16le').toString('base64')],{env:{...process.env,KS_TEX_LIST:list},stdio:'inherit'});
console.log('vertices',n,'triangles',index.length/3,meta);

