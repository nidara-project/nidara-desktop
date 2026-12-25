// SPDX-License-Identifier: GPL-3.0-or-later
// The picture. The mark's sky, glass and moving outline are gota.cpp's, ported to the GPU so the
// same drop can go on to become the desktop. See README.md for the passes.
import { W, H, LENGTH, sm, io, cl, mix, ga, desktop, camera, wall, agent } from './timeline.mjs';
import { under, over, words } from './paint.mjs';

const conf = await (await fetch('/config.json')).json();
const OW = conf.width, OH = conf.height, DS = conf.density, MAX = 24;
const canvas = document.querySelector('canvas'); canvas.width = OW; canvas.height = OH;
const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, preserveDrawingBuffer: true, powerPreference: 'high-performance' });
if (!gl.getExtension('EXT_color_buffer_float')) throw Error('needs EXT_color_buffer_float');
if (!gl.getExtension('OES_texture_float_linear')) throw Error('needs OES_texture_float_linear');
const aniso = gl.getExtension('EXT_texture_filter_anisotropic');

const HEAD = `#version 300 es
precision highp float; precision highp sampler2D;
in vec2 v; out vec4 o;
const float W=${W}., H=${H}.;
float sat(float x){return clamp(x,0.,1.);} float ga(float x){return abs(x)>3.3?0.:exp(-x*x);} float sm(float a,float b,float x){return smoothstep(a,b,x);}
vec3 hue(vec3 c,float a){const vec3 k=vec3(.57735);float s=sin(a),q=cos(a);return c*q+cross(k,c)*s+k*dot(k,c)*(1.-q);}
const vec3 ice=vec3(.66,.94,1.),blue=vec3(.12,.39,1.),lilac=vec3(.64,.52,1.),peach=vec3(1.,.56,.36),mint=vec3(.10,1.,.80);
uniform float T, skyGain, skyHue, flow;
vec3 sky(float u,float v){
  float mv=sin(.91*T-.63), w=v+.34*u-.072*mv-.075*sin(4.5*u+.88*T), m=ga((u+.05)*1.45);
  vec3 b=vec3(.009,.024,.062)+vec3(.027,.058,.113)*m;
  b+=blue*(.34*ga((w-.095)*5.45)*ga((u+.21)*2.12)); b+=mint*(.23*ga((w-.018)*8.8)*ga((u+.45)*2.55));
  b+=lilac*(.265*ga((w+.105)*5.8)*ga((u-.38)*2.52)); b+=peach*(.32*ga((w+.125)*9.)*ga((u-.46)*4.55));
  return b;}
// The desktop's wallpaper: the same light, with more of it: folds that catch it as they turn.
vec3 paper(float u,float v){
  vec3 b=sky(u,v)*mix(1.,skyGain,.8); float g=skyGain-1.;
  if(g>.001){ for(int i=0;i<4;i++){ float f=float(i);
    float c=v+.30*u+.17*sin(u*(1.7+.23*f)+T*.21+f*1.3)-.23+.145*f+.03*sin(u*5.+T*.33+f*2.);
    vec3 k=i==0?lilac:i==1?blue:i==2?mix(blue,mint,.55):peach;
    float edge=smoothstep(-.004,.006,c)*exp(-max(c,0.)*(6.5+f));
    b+=k*edge*(.17+.13*sin(u*2.4+f*1.9+T*.27))*g; b+=mix(k,vec3(1),.45)*exp(-abs(c-.003)*210.)*.16*g*(.6+.4*sin(u*3.+f+T*.4)); } }
  b=mix(vec3(dot(b,vec3(.3,.55,.15))),b,1.08); b=hue(b,skyHue); return b/(1.+max(vec3(0),b-.75)*.8);}
`;
const VERT = `#version 300 es
out vec2 v; void main(){ v=vec2((gl_VertexID<<1)&2,gl_VertexID&2); gl_Position=vec4(v*2.-1.,0,1);}`;
function program(fs, vs = VERT) {
    const p = gl.createProgram();
    for (const [k, s] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
        const h = gl.createShader(k); gl.shaderSource(h, s); gl.compileShader(h);
        if (!gl.getShaderParameter(h, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(h));
        gl.attachShader(p, h);
    }
    gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p));
    const at = {};
    return { use() { gl.useProgram(p); }, set(o) {
        for (const [n, x] of Object.entries(o)) {
            const l = at[n] ??= gl.getUniformLocation(p, n);
            if (x instanceof Float32Array) gl.uniform4fv(l, x); else if (Array.isArray(x)) gl[`uniform${x.length}f`](l, ...x); else gl.uniform1f(l, x);
        }
    }, tex(o) { Object.entries(o).forEach(([n, x], i) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, x.t || x); gl.uniform1i(at[n] ??= gl.getUniformLocation(p, n), i); }); } };
}
function texture(mips) {
    const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, mips ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    if (mips && aniso) gl.texParameterf(gl.TEXTURE_2D, aniso.TEXTURE_MAX_ANISOTROPY_EXT, 8);
    return t;
}
function target(w, h) {
    const t = texture(true); gl.texStorage2D(gl.TEXTURE_2D, 1 + Math.floor(Math.log2(Math.max(w, h))), gl.RGBA16F, w, h);
    const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
    return { t, f, w, h, begin() { gl.bindFramebuffer(gl.FRAMEBUFFER, f); gl.viewport(0, 0, w, h); }, mip() { gl.bindTexture(gl.TEXTURE_2D, t); gl.generateMipmap(gl.TEXTURE_2D); } };
}
class Sheet {
    constructor(w, h, scale) { this.c = document.createElement('canvas'); this.c.width = w; this.c.height = h; this.g = this.c.getContext('2d'); this.s = scale; this.t = texture(true); }
    paint(f) {
        this.g.setTransform(this.s, 0, 0, this.s, 0, 0); this.g.globalAlpha = 1; const r = f(this.g);
        gl.bindTexture(gl.TEXTURE_2D, this.t); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, this.c); gl.generateMipmap(gl.TEXTURE_2D);
        gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
        return r;
    }
}

// The mark's outline as a distance field, as studio.hpp makes it (inside positive).
const svg = await (await fetch('/logo.svg')).text(), body = svg.match(/ d="(M [^"]+)"/)[1], logo = new Path2D(body);
const K = 12, L = K * 176, field = texture(false);
{
    const n = body.match(/[\d.]+/g).map(Number), path = [[n[0], n[1]]];
    for (let i = 2; i < n.length; i += 6) {
        const a = path.at(-1), [bx, by, cx, cy, dx, dy] = n.slice(i, i + 6), m = 2 + Math.floor((Math.hypot(a[0] - bx, a[1] - by) + Math.hypot(cx - bx, cy - by) + Math.hypot(dx - cx, dy - cy)) * 3);
        for (let j = 1; j <= m; j++) { const t = j / m, u = 1 - t, f = (p, q, r, s) => u * u * u * p + 3 * u * u * t * q + 3 * u * t * t * r + t * t * t * s; path.push([f(a[0], bx, cx, dx), f(a[1], by, cy, dy)]); }
    }
    const data = new Float32Array(L * L), row = new Float32Array(L);
    for (let i = 0; i < L; i++) {
        const y = i / K + 12, cuts = []; row.fill(1000); let a = path.at(-1);
        for (const b of path) {
            const dx = b[0] - a[0], dy = b[1] - a[1], vy = y - a[1];
            if ((y < a[1]) !== (y < b[1])) cuts.push(a[0] + dx * vy / dy);
            if (Math.abs(vy) < 31) {
                const inv = 1 / Math.max(1e-7, dx * dx + dy * dy), end = Math.min(L, (a[0] + 19) * K | 0);
                for (let j = Math.max(0, (a[0] - 43) * K | 0); j < end; j++) { const vx = j / K + 12 - a[0], t = cl((vx * dx + vy * dy) * inv), p = vx - t * dx, q = vy - t * dy, d = p * p + q * q; if (d < row[j]) row[j] = d; }
            }
            a = b;
        }
        cuts.sort((p, q) => p - q); let k = 0;
        for (let j = 0; j < L; j++) { while (k < cuts.length && cuts[k] < j / K + 12) k++; data[i * L + j] = Math.sqrt(row[j]) * (k % 2 ? 1 : -1); }
    }
    gl.bindTexture(gl.TEXTURE_2D, field); gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32F, L, L, 0, gl.RED, gl.FLOAT, data);
}

const pBack = program(HEAD + `uniform sampler2D sheet;
void main(){ vec2 p=vec2(v.x*W,(1.-v.y)*H); vec3 b=paper((p.x-W*.5)/H,(p.y-H*.5)/H); vec4 s=texture(sheet,v); o=vec4(b*(1.-s.a)+s.rgb,1);}`);

const pGlass = program(HEAD + `uniform sampler2D back, top, mark;
uniform float N, k, gloss, bright, melt, thick; uniform vec4 pill; uniform vec4 R[${MAX}], P[${MAX}];
uniform vec4 M /* x y zoom on */, A /* travel settle cy stretch */, B /* drop bridge breath glint */, C /* lift erode t dot */, AG /* x y r on */, AV;
float join(float a,float b,float k){float h=max(k-abs(a-b),0.);return max(a,b)+.25*h*h/k;}
float ink0(vec2 p){ return texture(mark,((p-12.)*12.+.5)/2112.).r; }
// The mark as it is written: one liquid stroke along its spine, its tip always round. Cutting the
// finished letter with a moving stain, as gota.cpp does, leaves notches at the elbows.
const vec2 S[20]=vec2[20](vec2(59.00,134.60),vec2(59.00,74.00),vec2(59.17,70.65),vec2(59.66,68.10),vec2(60.49,66.35),vec2(61.65,65.40),vec2(63.14,65.25),vec2(64.96,65.90),vec2(67.12,67.35),vec2(69.60,69.60),vec2(130.40,130.40),vec2(132.88,132.65),vec2(135.04,134.10),vec2(136.86,134.75),vec2(138.35,134.60),vec2(139.51,133.65),vec2(140.34,131.90),vec2(140.83,129.35),vec2(141.00,126.00),vec2(141.00,100.40));
// Melting, the spine lies down: its height goes and its width becomes the capsule's.
vec2 spine(int i){ vec2 a=S[i]; if(melt<=0.) return a; float r=(pill.z-pill.w)/M.z, c=(pill.x-M.x)/M.z+99.38; return mix(a,vec2(c+(a.x-100.)/41.*r,(pill.y-M.y)/M.z+100.1),melt); }
float stroke(vec2 p){ float left=A.x, R0=mix(14.45,pill.w/M.z,melt)*C.x, web=15.*(1.-melt); vec3 leg[3]=vec3[3](vec3(0,0,-99),vec3(0,0,-99),vec3(0,0,-99)); vec2 tip=spine(0);
  for(int i=0;i<19;i++){ if(left<0.&&melt<=0.) break; vec2 a=spine(i), e=spine(i+1)-a; float l=max(length(e),1e-4), m=melt>0.?1.:min(1.,left/l); left-=l; tip=a+e*m;
    vec2 q=p-a-e*min(m,sat(dot(p-a,e)/(l*l))); float D=R0-length(q); int g=i<5?0:i<14?1:2; if(D>leg[g].z) leg[g]=vec3(q/max(length(q),.001),D); }
  // Legs only web where they face each other, so the outside of an elbow stays true.
  float d=leg[0].z;
  if(leg[1].z>-90.) d=join(d,leg[1].z,.001+web*sat(.5-.5*dot(leg[0].xy,leg[1].xy)));
  if(leg[2].z>-90.) d=join(d,leg[2].z,.001+web*sat(.5-.5*dot(leg[1].xy,leg[2].xy)));
  return melt>0.?d:join(d,(14.45+.35*sat(A.x/30.))*C.x-length(p-tip),.8); }
// gota.cpp, Scene::sdf, in the mark's own units.
float letter(vec2 p){
  if(M.w<.5||p.x<14.||p.y<-40.||p.x>186.||p.y>186.) return -60.;
  float e=p.x-141., f=p.y-100., t=C.z, d=ink0(p+vec2(0,B.z*ga(e/18.)*ga(f/29.)));
  if(p.y<14.) d=-60.;
  if(A.y<1.) d=mix(stroke(p),d,A.y);
  d-=C.y;
  if(B.x>.01&&C.w>.5) d=join(d,B.x-length(vec2(e*(1.+A.w),(p.y-A.z)/(1.+A.w))),B.y);
  return d;}
vec2 unit(vec2 p){return (p-M.xy)/M.z+vec2(99.38,100.1);}
float pane(vec2 p,int i){ vec2 h=R[i].zw; float r=min(P[i].x,min(h.x,h.y)); vec2 q=abs(p-R[i].xy)-h+r, m=max(q,0.);
  float n=r<min(h.x,h.y)-1.?2.5:2.; return -(pow(pow(m.x,n)+pow(m.y,n)+1e-9,1./n)+min(max(q.x,q.y),0.)-r);}
float body(vec2 p){ return letter(unit(p))*M.z; }
float shape(vec2 p){ float d=-400.; if(M.w>.5) d=body(p); for(int i=0;i<int(N);i++) d=join(d,pane(p,i),k); return d;}
vec3 roll(vec3 c){return mix(c,.69+.33*(1.-exp((.69-c)/.33)),step(.69,c));}
// gota.cpp, Scene::glass: d in the mark's units, n the outward normal.
vec3 liquid(vec2 q,vec2 n,float d,float u,float w,float t){
  float z=max(0.,d), an=.80*pow(sat(1.-z/6.4),2.)+.39*ga(z/10.4), X=n.x*an, Y=n.y*an;
  float a=1.7*X+1.25*Y+2.6*u+1.3*w+.18*sin(6.*u-8.*w+t*1.72)-2.4*flow+1.05, b=Y*2.35-.78*X+w*3.1-u*.89+.35*cos(u*9.+t*1.5)-.48;
  vec3 c=vec3(.025,.080,.15)+sky(u-X*.71,w-Y*.72-.02)*1.06;
  c+=blue*(.31*ga((a-.37)*3.1))+mint*(.32*ga((a-.1)*4.8))+ice*(.72*ga(8.*a)+.26*ga((a+.095)*2.3))+lilac*(.38*ga((b+.42)*3.5))+peach*(.49*ga((b+.18)*6.))+vec3(.94*ga(15.*b)+.64*ga(22.*(a+.055)));
  float f=.5+.5*cos(4.9*n.x+2.3*n.y-t*2.6+u*7.);
  c+=mix(blue,mint,f)*((.46+.47*f)*ga((d-1.6)*1.06))+ice*((.62+.54*f)*ga(d/.35)+.31*ga((d-.77)*6.));
  c+=.6*ga((a-.32)*8.)*ga((b+.24)*3.7)+ice*(.48*B.w*ga(length(q-vec2(141,74))/20.));
  return roll(c);}
vec3 soft(vec2 p,float lod){ vec3 c=vec3(0); float r=exp2(lod)/${DS}.*.8, n=0.;
  for(int i=0;i<12;i++){ float a=float(i)*2.39996, q=sqrt((float(i)+.5)/12.); c+=textureLod(back,vec2(p.x+cos(a)*q*r*1.6,H-p.y-sin(a)*q*r*1.6)/vec2(W,H),lod).rgb; n++; } return c/n;}
void main(){
  vec2 p=vec2(v.x*W,(1.-v.y)*H); float u=(p.x-W*.5)/H, w=(p.y-H*.5)/H;
  vec3 c=textureLod(back,v,0.).rgb; float d=shape(p), px=1./${DS}.;
  if(d>-60.){
    float S=thick; float du=d/S;
    int near=0; float best=-1e4; for(int i=0;i<int(N);i++){ float q=pane(p,i); if(q>best){best=q;near=i;} }
    float pres=N>0.5&&(M.w<.5||best>body(p))?P[near].y:C.x;
    // Light it throws round itself while it is liquid; a plain shadow once it is a pane.
    float g=ga((du+2.)/6.7); vec3 lit=c+mix(blue,ice,.38)*(.075*g)+ice*(.22*B.w*ga(length(unit(p)-vec2(141,80))/13.)*M.w); lit*=1.-.19*ga((du+2.35)/3.2);
    float sh=d<0.?.34*exp(-pow(max(0.,-shape(p-vec2(0,7)))/17.,1.25)):0.;
    c=mix(c,mix(c*(1.-sh),lit,gloss),pres);
    if(d>-px){
      float s=mix(1.2,S*(1.05+sm(1.,10.,du)*4.1),max(gloss,.0)); 
      vec2 n=vec2(shape(p-vec2(s,0))-shape(p+vec2(s,0)),shape(p-vec2(0,s))-shape(p+vec2(0,s)))*.5/s;
      vec3 gl=vec3(0);
      if(gloss<1.){ float b=sat(1.-d/15.), bend=b*b*b; vec2 nn=length(n)>.001?normalize(n):vec2(0);
        gl=soft(p-nn*bend*30.,mix(4.4,2.2,bend)); float y=dot(gl,vec3(.3,.59,.11)); gl=mix(vec3(y),gl,1.4); gl=gl*.70+.052; 
        float up=nn.y*nn.y; gl+=ga(d/1.1)*(.06+.50*up)+ga((d-3.)/4.)*.055*up; gl*=1.-.22*ga((d-1.)/1.6)*(1.-up); gl+=.03*sat(1.-(p.y-R[near].y+R[near].w)/(2.*R[near].w)); }
      if(gloss>0.) gl=mix(gl,liquid(unit(p),n,du,u,w,C.z),gloss);
      c=mix(c,gl,sm(-px,px,d)*pres);
    }
  }
  vec4 s=texture(top,v); c=c*(1.-s.a)+s.rgb;
  // The agent: a drop born of the dot of the i, drawn out by its own speed.
  if(AG.w>0.){ vec2 q=p-AG.xy; float sp=min(length(AV.xy)/2600.,.42); vec2 dir=length(AV.xy)>1.?normalize(AV.xy):vec2(1,0), l=vec2(dot(q,dir),dot(q,vec2(-dir.y,dir.x)));
    l=vec2(l.x/(1.+sp),l.y*(1.+sp*.7)); float r=AG.z*(1.+.05*sin(T*3.1)), D=r-length(l), e=D/r*14.; vec2 n=q/max(length(q),.001);
    c+=mint*(.42*exp(-max(0.,-D)/(r*.85)))*AG.w+ice*.10*exp(-max(0.,-D)/(r*3.))*AG.w;
    c=mix(c,liquid(vec2(0),n,e,q.x/r*.11+.02*sin(T),q.y/r*.11,T)+mint*.16+.1,sm(-px*1.5,px*1.5,D)*AG.w); }
  o=vec4(c*bright,1);}`);

const pVoid = program(HEAD + `uniform float dim; void main(){ float u=(v.x-.5)*${(OW / OH).toFixed(6)}, w=.5-v.y; o=vec4(sky(u,w)*dim,1);}`);
const pPlane = program(`#version 300 es
precision highp float; precision highp sampler2D; in vec2 v; out vec4 o; uniform sampler2D tex; uniform vec4 L /* grey level pulse white */; uniform vec2 E /* radius alpha */;
void main(){ vec3 c=texture(tex,v,-.6).rgb; vec2 h=vec2(${W / 2}.,${H / 2}.), q=abs(v-.5)*vec2(${W}.,${H}.)-h+E.x; float d=-(length(max(q,0.))+min(max(q.x,q.y),0.)-E.x), a=E.x<.5?1.:smoothstep(0.,fwidth(d)*1.4,d);
 c=mix(vec3(dot(c,vec3(.3,.55,.15)))*vec3(.8,.9,1.1),c,L.x)*L.y; float rim=exp(-d/(2.+fwidth(d)))*step(.5,E.x); c+=rim*(.22+L.z*vec3(.5,1.3,1.2)); c+=L.z*(vec3(.05,.24,.22)+c*.5); c=mix(c,vec3(.75,.95,1.),L.w); o=vec4(c,1.)*a*E.y; }`,
`#version 300 es
out vec2 v; uniform vec3 X,Y,O; uniform vec2 G; const vec2 q[4]=vec2[4](vec2(0,0),vec2(1,0),vec2(0,1),vec2(1,1));
void main(){ v=q[gl_VertexID]; vec2 a=(v-.5)*vec2(${W / H},1.); vec3 p=O+X*a.x+Y*a.y; float w=1.-p.z/2.4; gl_Position=vec4(p.x*2./${(OW / OH).toFixed(6)}*1.,p.y*2.,0,w)+vec4(G,0,0)*0.;}`);
const pFinal = program(HEAD + `uniform sampler2D scene, text; uniform float dimText, fade, seed, flash;
void main(){ vec2 uv=vec2(v.x,1.-v.y); vec3 c=textureLod(scene,uv,0.).rgb, b=vec3(0);
 for(int i=2;i<7;i++){ vec3 s=vec3(0); float r=exp2(float(i))/${OW}.; for(int j=0;j<6;j++){ float a=float(j)*1.0472+float(i); s+=textureLod(scene,uv+vec2(cos(a),sin(a)*${(OW / OH).toFixed(4)})*r*.8,float(i)).rgb; } s/=6.; b+=max(s-.42,0.)*vec3(1.05,1.,1.05); }
 c+=b*.16; vec2 q=(uv-.5)*vec2(1.,.92); c*=1.-.55*dot(q,q)*1.1;
 c*=1.-dimText*.93*smoothstep(.27,.04,uv.y);
 vec4 t=texture(text,uv); float halo=textureLod(text,uv,5.).a; c*=1.-.25*halo; c=c*(1.-t.a)+t.rgb; c+=vec3(.55,.8,1.)*halo*.05; c+=flash*vec3(.5,.8,1.);
 uvec2 g=uvec2(gl_FragCoord.xy); uint h=g.x+g.y*32768u+uint(seed)*2654435u; h=(h^(h>>16))*0x7feb352du; h=(h^(h>>15))*0x846ca68bu; h^=h>>16; 
 c+=(float(h)/4294967296.-.5)*3.2/255.; o=vec4(c*fade,1);}`);

gl.bindVertexArray(gl.createVertexArray());
const tri = () => gl.drawArrays(gl.TRIANGLES, 0, 3);
const A = target(W * DS, H * DS), Bt = target(W * DS, H * DS), S = target(OW, OH), snaps = [0, 1, 2, 3].map(() => target(W, H));
const lower = new Sheet(W * DS, H * DS, DS), upper = new Sheet(W * DS, H * DS, DS), text = new Sheet(OW, OH, 1);

function drawDesktop(t, v, into) {
    const s = desktop(t, v), m = s.mark;
    lower.paint(c => under(c, s)); upper.paint(c => over(c, s, logo));
    const sky = { T: t, skyGain: s.sky, skyHue: s.hue || 0, flow: m.flow ?? 1 };
    gl.disable(gl.BLEND);
    A.begin(); pBack.use(); pBack.set(sky); pBack.tex({ sheet: lower.t }); tri(); A.mip();
    const R = new Float32Array(MAX * 4), P = new Float32Array(MAX * 4);
    s.shapes.forEach((p, i) => { R.set([p.x, p.y, p.hx, p.hy], i * 4); P.set([p.r, p.a, 0, 0], i * 4); });
    const g = v ? { on: 0, p: [0, 0], v: [0, 0], r: 1 } : agent(t);
    into.begin(); pGlass.use(); pGlass.tex({ back: A, top: upper.t, mark: field });
    pGlass.set({ ...sky, melt: m.melt || 0, pill: m.pill || [0, 0, 1, 1], thick: m.on ? Math.max(3, mix(m.zoom, 3, m.melt || 0)) : 3, N: s.shapes.length, k: s.k, gloss: s.shapes.length ? s.gloss : 1, bright: 1, R, P,
        M: [m.x || 0, m.y || 0, m.zoom || 1, m.on ? 1 : 0], A: [m.travel || 0, m.settle ?? 1, m.cy || 0, m.stretch || 0], B: [m.drop || 0, m.bridge || .001, m.breath || 0, m.glint || 0],
        C: [m.on ? m.lift : 1, m.erode || 0, m.t || t, m.dotOff ? 0 : 1], AG: [...g.p, g.r, g.on], AV: [...g.v, 0, 0] });
    tri(); into.mip();
}
drawDesktop(47.9, 0, snaps[0]); for (let v = 1; v < 4; v++) drawDesktop(47, v, snaps[v]);

function plane(tex, p) {
    const cx = Math.cos(p.rx || 0), sx = Math.sin(p.rx || 0), cy = Math.cos(p.ry || 0), sy = Math.sin(p.ry || 0), cz = Math.cos(p.rz || 0), sz = Math.sin(p.rz || 0), s = p.s;
    const turn = ([x, y, z]) => { [x, y] = [x * cz - y * sz, x * sz + y * cz]; [y, z] = [y * cx - z * sx, y * sx + z * cx];[x, z] = [x * cy + z * sy, -x * sy + z * cy]; return [x, y, z]; };
    pPlane.set({ X: turn([s, 0, 0]), Y: turn([0, s, 0]), O: p.o, L: p.look || [1, 1, 0, 0], E: [p.radius ?? 0, p.a ?? 1], G: [0, 0] }); pPlane.tex({ tex });
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
}
export function draw(t) {
    drawDesktop(t, 0, Bt);
    const c = camera(conf.flat ? 0 : t), w = wall(conf.flat ? 0 : t), flat = Math.abs(c.s - 1) + Math.abs(c.x) + Math.abs(c.y) < 1e-4;
    S.begin(); gl.disable(gl.BLEND); pVoid.use(); pVoid.set({ T: t, skyGain: 1, skyHue: 0, flow: 0, dim: w.on ? mix(.55, .3, w.back) : .62 }); tri();
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); pPlane.use();
    const round = 26 * sm(.0, .06, Math.abs(1 - c.s));
    if (!w.on) plane(Bt, { s: c.s, o: [c.x, c.y, 0], rx: c.rx, ry: c.ry, radius: flat ? 0 : round });
    else {
        if (t > 48.3) plane(Bt, { s: 1, o: [0, 0, 0], a: sm(48.3, 49.3, t) });
        // One desktop, then all of them: the wall leans away and the news crosses it from the middle.
        const back = w.back, gs = mix(c.s, .235, back), items = [];
        const RX = mix(c.rx, -.42, back), RY = mix(c.ry, .30 - w.drift * 2, back), gx = mix(c.x, 0, back), gy = mix(c.y, 0, back);
        for (let j = -6; j <= 6; j++) for (let i = -7; i <= 7; i++) {
            const me = !i && !j, dist = Math.hypot(i * 1.25, j), x = i * 1.9 + (j & 1 ? .95 : 0), y = j * 1.13;
            const cx = Math.cos(RX), sx = Math.sin(RX), cy = Math.cos(RY), sy = Math.sin(RY);
            let X = x * gs, Y = y * gs, Z = -.05 * (x * x + y * y) * gs * back * .22; [Y, Z] = [Y * cx - Z * sx, Y * sx + Z * cx];[X, Z] = [X * cy + Z * sy, -X * sy + Z * cy]; X += gx; Y += gy;
            const news = me ? 1 : sm(dist - .2, dist + .9, w.wave), pulse = me ? ga((t - 44.75) * 2.6) : ga((w.wave - dist - .3) * 1.1);
            // Home: each one a point of light, drawn round and into the drop that writes the letter.
            const t0 = .02 + dist * .05, q = io(t0, t0 + 1.15, w.home), sw = q * (1 - q) * 2.2;
            const tx = -.197 + (((i * 37 + j * 17 + 700) % 11) / 11 - .5) * .03, ty = -.106 + (((i * 13 + j * 29 + 900) % 7) / 7 - .5) * .03;
            const k = 1 - q, xx = tx + (X - tx) * k - (Y - ty) * sw * .5, yy = ty + (Y - ty) * k + (X - tx) * sw * .5;
            if (q >= 1 || (!me && back < .02)) continue;
            const s0 = gs * (1 + .05 * pulse);
            items.push({ z: Z, tex: me ? (t > 47.9 ? snaps[0] : Bt) : snaps[1 + ((i * 5 + j * 3 + 99) % 3)], p: {
                s: s0 * mix(1, .012, q), o: [xx, yy, Z * k + pulse * .04 * back], rx: RX * k, ry: RY * k, rz: sw * .6,
                radius: mix(round || 26, 34, back) + q * 300, a: (me ? 1 : sm(.05, .5, back)) * (1 - sm(.93, 1, q)), look: [news, mix(.26, 1, news) * mix(1, sm(2.6, .4, -Z), .7), pulse * (me ? .8 : .75), sm(.72, 1, q)] } });
        }
        items.sort((a, b) => a.z - b.z).forEach(k => plane(k.tex, k.p));
    }
    S.mip(); gl.disable(gl.BLEND);
    const dim = text.paint(g => words(g, conf.flat ? -1 : t, OW, OH, conf.desk));
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, OW, OH);
    pFinal.use(); pFinal.tex({ scene: S, text: text.t });
    pFinal.set({ T: t, dimText: dim, fade: sm(0, .5, t) * (1 - sm(LENGTH - .7, LENGTH - .05, t)), seed: Math.round(t * 60) % 997, flash: .05 * ga((t - 53.37) * 7) + .06 * ga((t - 12.7) * 8) });
    tri();
}
await document.fonts.load('500 60px "Inter Display"');
const bytes = new Uint8Array(OW * OH * 4), say = (path, body) => fetch(path, { method: 'POST', body });
if (conf.times) {
    for (const [i, t] of conf.times.entries()) {
        draw(t); gl.readPixels(0, 0, OW, OH, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
        await say('/frame?i=' + i, bytes);
    }
    const e = gl.getError(); if (e) await say('/log', 'GL error ' + e);
    await say('/done', gl.getParameter(gl.getExtension('WEBGL_debug_renderer_info')?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER));
} else { const t0 = performance.now(); (function loop() { draw(((performance.now() - t0) / 1000) % LENGTH); requestAnimationFrame(loop); })(); }
