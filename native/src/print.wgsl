struct Scene {
 vp:mat4x4f, light:mat4x4f, eye:vec4f, state:vec4f, focus:vec4f, finish:vec4f
}
@group(0) @binding(0) var<uniform> u:Scene;
@group(0) @binding(1) var shadow:texture_depth_2d;
@group(0) @binding(2) var comp:sampler_comparison;
@group(0) @binding(3) var<storage,read> heights:array<f32>;

struct ObjVertex {
 @location(0) p:vec3f, @location(1) n:vec3f,
 @location(2) a:vec4f, @location(3) b:vec4f, @location(4) col:vec4f
}

struct PathVertex {
 @location(0) p:vec3f, @location(1) n:vec3f,
 @location(2) a:vec4f, @location(3) b:vec4f,
 @location(4) col:vec4f, @location(5) step_id:f32,
 @location(6) axis_p:vec2u, @location(7) foot_p:vec2u, @location(8) delta_p:vec2u
}

struct Out {
 @builtin(position) clip:vec4f, @location(0) pos:vec3f, @location(1) norm:vec3f,
 @location(2) @interpolate(flat) color:vec4f, @location(3) layer:vec2f
}

fn obj_pos_only(v:ObjVertex)->vec3f {

 let k=v.col.w;
 if(v.a.w<0.0){
  let halfsize=v.b.xyz*0.5;
  let r=min(-v.a.w,min(halfsize.x,min(halfsize.y,halfsize.z))*0.96);
  var pos=v.a.xyz+v.p*(halfsize-r)+r*v.n;
  if(k==7.){
   if(v.p.z>0.){
    pos.z+=30.*(v.n.z-1.);
   }
   pos.z+=.10*pos.y;
  }
  return pos;
 }
 let a=v.a.xyz;
 let b=v.b.xyz;
 let d=normalize(b-a+vec3f(1e-7,0.,0.));
 let x=normalize(cross(d,select(vec3f(0.,0.,1.),vec3f(0.,1.,0.),abs(d.z)>0.99)));
 let y=cross(x,d);
 let diameter=mix(v.a.w,v.b.w,v.p.z);
 return mix(a,b,v.p.z)+0.5*(v.p.x*x+v.p.y*y)*diameter;
}

fn mesh_position(v:ObjVertex,shift:vec2f)->vec3f {
 let radius=select(0.,u.finish.w,v.col.w==11.);
 return v.p+v.a.xyz+vec3f(shift*radius,0.);
}
@vertex fn depth_mesh(v:ObjVertex,@location(5) shift:vec2f)->@builtin(position) vec4f {
 return u.light*vec4f(mesh_position(v,shift),1.);
}
@vertex fn vs_mesh(v:ObjVertex,@location(5) shift:vec2f)->Out {
 var o:Out;
 o.pos=mesh_position(v,shift);
 o.norm=v.n;
 o.color=v.col;
 o.clip=u.vp*vec4f(o.pos,1.);
 return o;
}

@vertex fn depth_obj(v:ObjVertex)->@builtin(position) vec4f {
 return u.light*vec4f(obj_pos_only(v),1.);
}

@vertex fn vs_obj(v:ObjVertex)->Out {
 var o:Out;
 o.color=v.col;

 let k=v.col.w;
 if(v.a.w<0.0){
  let halfsize=v.b.xyz*0.5;
  let r=min(-v.a.w,min(halfsize.x,min(halfsize.y,halfsize.z))*0.96);
  o.pos=v.a.xyz+v.p*(halfsize-r)+r*v.n;
  o.norm=v.n;
  if(k==7.){
   if(v.p.z>0.){
    o.pos.z+=30.*(v.n.z-1.);
    o.norm.z*=39./69.;
   }
   o.pos.z+=.10*o.pos.y;
   o.norm.y-=.10*o.norm.z;
  }
 }else{
  let a=v.a.xyz;
  let b=v.b.xyz;
  let d=normalize(b-a+vec3f(1e-7,0.,0.));
  let x=normalize(cross(d,select(vec3f(0.,0.,1.),vec3f(0.,1.,0.),abs(d.z)>0.99)));
  let y=cross(x,d);
  let diameter=mix(v.a.w,v.b.w,v.p.z);
  o.pos=mix(a,b,v.p.z)+0.5*(v.p.x*x+v.p.y*y)*diameter;
  o.norm=x*v.n.x+y*v.n.y+d*(v.n.z+select(0.,(v.a.w-v.b.w)*.5/max(length(b-a),.0001),v.n.z==0.));
 }
 o.clip=u.vp*vec4f(o.pos,1.);
 return o;
}

@vertex fn depth_path(v:PathVertex)->@builtin(position) vec4f {
 let axis0=unpack2x16float(v.axis_p.x);
 let axis1=unpack2x16float(v.axis_p.y);
 var pos:vec3f;
 if(dot(axis0,axis0)>0.){
  let a=v.a.xyz;
  let b=v.b.xyz;
  let h=abs(v.b.w);
  let t=v.p.z*select(1.,max(0.00001,u.state.y),v.step_id==u.state.x+10.);
  let top=mix(a.xy+axis0*v.p.x,b.xy+axis1*v.p.x,t);
  var xy=top;
  if(v.p.y<0. && u.focus.w>0.){
   let foot0=unpack2x16float(v.foot_p.x);
   let foot1=unpack2x16float(v.foot_p.y);
   let d0=unpack2x16float(v.delta_p.x);
   let d1=unpack2x16float(v.delta_p.y);
   xy=mix(a.xy+d0+foot0*v.p.x,b.xy+d1+foot1*v.p.x,t);
  }
  let rise=(v.p.y+1.)*0.5;
  pos=vec3f(xy,mix(a.z,b.z,t)-h*(1.-rise)-u.state.z);
 }else{
  var a=v.a.xyz;
  var b=v.b.xyz;
  if(v.step_id==u.state.x+10.){b=mix(a,b,max(0.00001,u.state.y));}
  a.z-=u.state.z;
  b.z-=u.state.z;
  let d=normalize(b-a+vec3f(1e-7,0.,0.));
  let x=normalize(cross(d,select(vec3f(0.,0.,1.),vec3f(0.,1.,0.),abs(d.z)>0.99)));
  let y=cross(x,d);
  let diameter=mix(v.a.w,v.b.w,v.p.z);
  pos=mix(a,b,v.p.z)+0.5*(v.p.x*x+v.p.y*y)*diameter;
 }
 return u.light*vec4f(pos,1.);
}

@vertex fn vs_path(v:PathVertex)->Out {
 var o:Out;
 o.color=v.col;
 let axis0=unpack2x16float(v.axis_p.x);
 let axis1=unpack2x16float(v.axis_p.y);
 if(dot(axis0,axis0)>0.){
  let flags=u32(round(v.col.w*255.));
  let a=v.a.xyz;
  let b=v.b.xyz;
  let h=abs(v.b.w);
  // Cull sealed bottom faces (matched below) and sealed top faces (matched above, >=2 layers below nozzle).
  if(u.focus.w>0.){
   if(v.n.y<-0.5 && (flags&1u)!=0u){
    o.clip=vec4f(0.,0.,0.,0.);
    return o;
   }
   if(v.n.y>0.5 && (flags&2u)!=0u && a.z<u.state.z-h*1.5){
    o.clip=vec4f(0.,0.,0.,0.);
    return o;
   }
  }
  let t=v.p.z*select(1.,max(0.00001,u.state.y),v.step_id==u.state.x+10.);
  let offset=mix(axis0,axis1,t);
  let tangent=normalize(b.xy-a.xy);
  let radial=normalize(offset);
  let axis=select(radial,vec2f(tangent.y,-tangent.x),abs(dot(tangent,radial))>0.42);
  let foot0=unpack2x16float(v.foot_p.x);
  let foot1=unpack2x16float(v.foot_p.y);
  let d0=unpack2x16float(v.delta_p.x);
  let d1=unpack2x16float(v.delta_p.y);
  let top=mix(a.xy+axis0*v.p.x,b.xy+axis1*v.p.x,t);
  let foot=mix(a.xy+d0+foot0*v.p.x,b.xy+d1+foot1*v.p.x,t);
  let rise=(v.p.y+1.)*0.5;
  let xy=select(top,foot,v.p.y<0. && u.focus.w>0.);
  o.pos=vec3f(xy,mix(a.z,b.z,t)-h*(1.-rise)-u.state.z);
  let shift=-mix(d0,d1,t);
  let side=vec3f(axis,-dot(axis,shift)*u.focus.w/h);
  o.norm=side*v.n.x+vec3f(0.,0.,v.n.y)+vec3f(tangent,0.)*v.n.z;
  if((flags&4u)!=0u && u.finish.z>0.) {
    // True deposited geometry remains unchanged. Share the continuous
    // surface normal across nearby terrace faces at low magnification.
    let n0=vec3f(foot0,d0.x);
    let n1=vec3f(foot1,d0.y);
    let guide=normalize(mix(n0,n1,t)+vec3f(1e-7));
    let pixels=h*1.95*u.state.w/max(.001,(u.vp*vec4f(o.pos,1.)).w);
    let resolved=smoothstep(2.,7.,pixels);
    let facing=dot(n0+n1,vec3f(tangent.y,-tangent.x,0.)*v.n.x+vec3f(0.,0.,v.n.y)+vec3f(tangent,0.)*v.n.z);
    let facingGuide=select(-guide,guide,facing>=0.);
    o.norm=mix(normalize(o.norm),facingGuide,.89-.56*resolved);
  }
  o.color.w=select(5.,-h,v.b.w<0.);
  o.layer=vec2f(v.p.y,h*abs(v.n.x));
 }else{
  var a=v.a.xyz;
  var b=v.b.xyz;
  if(v.step_id==u.state.x+10.){b=mix(a,b,max(0.00001,u.state.y));}
  a.z-=u.state.z;
  b.z-=u.state.z;
  o.color.w=5.;
  let d=normalize(b-a+vec3f(1e-7,0.,0.));
  let x=normalize(cross(d,select(vec3f(0.,0.,1.),vec3f(0.,1.,0.),abs(d.z)>0.99)));
  let y=cross(x,d);
  let diameter=mix(v.a.w,v.b.w,v.p.z);
  o.pos=mix(a,b,v.p.z)+0.5*(v.p.x*x+v.p.y*y)*diameter;
  o.norm=x*v.n.x+y*v.n.y+d*(v.n.z+select(0.,(v.a.w-v.b.w)*.5/max(length(b-a),.0001),v.n.z==0.));
 }
 o.clip=u.vp*vec4f(o.pos,1.);
 return o;
}

const BLOCKER_OFFSETS = array<vec2f, 10>(
 vec2f(0.0006432, 0.0004760),
 vec2f(-0.0020892, 0.0002190),
 vec2f(0.0022984, -0.0025317),
 vec2f(-0.0001815, 0.0046965),
 vec2f(-0.0036864, -0.0047311),
 vec2f(0.0070794, 0.0018691),
 vec2f(-0.0072323, 0.0046958),
 vec2f(0.0026952, -0.0095264),
 vec2f(0.0052596, 0.0098874),
 vec2f(-0.0124952, -0.0038385),
);

const PCF_TAPS = array<vec3f, 24>(
 vec3f(0.14191, 0.02581, 0.14424),
 vec3f(-0.22848, 0.09876, 0.24891),
 vec3f(0.14170, -0.28966, 0.32248),
 vec3f(0.12352, 0.36120, 0.38174),
 vec3f(-0.37122, -0.22253, 0.43281),
 vec3f(0.45346, -0.15583, 0.47949),
 vec3f(-0.25479, 0.45577, 0.52216),
 vec3f(-0.14764, -0.54180, 0.56156),
 vec3f(0.51763, 0.29944, 0.59800),
 vec3f(-0.60958, 0.17266, 0.63356),
 vec3f(0.35100, -0.56817, 0.66784),
 vec3f(0.14161, 0.68603, 0.70050),
 vec3f(-0.62903, -0.37743, 0.73357),
 vec3f(0.73938, -0.17737, 0.76036),
 vec3f(-0.44089, 0.65403, 0.78876),
 vec3f(-0.11902, -0.80876, 0.81747),
 vec3f(0.72043, 0.44434, 0.84644),
 vec3f(-0.85595, 0.17822, 0.87431),
 vec3f(0.52291, -0.73651, 0.90327),
 vec3f(0.08875, 0.92772, 0.93195),
 vec3f(-0.79999, -0.50608, 0.94661),
 vec3f(0.95875, -0.17492, 0.97458),
 vec3f(-0.59887, 0.80473, 1.00311),
 vec3f(-0.05226, -1.01950, 1.02084),
);

fn grid(uv:vec2f)->f32{
 let size=max(fwidth(uv),vec2f(0.0001));
 let d=abs(fract(uv+0.5)-0.5)/size;
 let weight=(1.-smoothstep(vec2f(.0),vec2f(1.),d))*(1.-smoothstep(vec2f(.21),vec2f(.48),size));
 return max(weight.x,weight.y);
}
fn shadowLight(p:vec3f,n:vec3f,ground:bool)->f32 {
 let m=u.light*vec4f(p+n*.38,1.);
 let uv=m.xy*vec2f(.5,-.5)+.5;
 let edge=max(abs(m.x),abs(m.y));
 if(edge>1.) {return 1.;}
 let fade=smoothstep(.82,1.,edge);
 if(u.eye.w>=16.){
  let z=m.z-.0006;
  var shade=textureSampleCompareLevel(shadow,comp,uv+vec2f(-.001,-.001),z);
  shade+=textureSampleCompareLevel(shadow,comp,uv+vec2f(.001,-.001),z);
  shade+=textureSampleCompareLevel(shadow,comp,uv+vec2f(-.001,.001),z);
  shade+=textureSampleCompareLevel(shadow,comp,uv+vec2f(.001,.001),z);
  return mix(shade*.25,1.,fade);
 }
 var blockers=0.;
 var gap=0.;
 for(var i=0;i<10;i++){
  let sample=uv+BLOCKER_OFFSETS[i];
  let d=m.z-textureLoad(shadow,vec2i(sample*2048.),0);
  if(d>.001){blockers+=1.;gap+=d;}
 }
 if(blockers==0.){
  let z=m.z-.00045;
  var shade=textureSampleCompareLevel(shadow,comp,uv+vec2f(-.0005,-.0005),z);
  shade+=textureSampleCompareLevel(shadow,comp,uv+vec2f(.0005,-.0005),z);
  shade+=textureSampleCompareLevel(shadow,comp,uv+vec2f(-.0005,.0005),z);
  shade+=textureSampleCompareLevel(shadow,comp,uv+vec2f(.0005,.0005),z);
  return mix(shade*.25,1.,fade);
 }
 let radius=clamp(.0007+.46*gap/blockers,.0007,select(.012,.036,ground));
 let biasScale=radius*.13;
 var sum=0.;
 for(var i=0;i<24;i++){
  let tap=PCF_TAPS[i];
  sum+=textureSampleCompareLevel(shadow,comp,uv+tap.xy*radius,m.z-.00036-tap.z*biasScale);
 }
 return mix(sum*(1./24.),1.,fade);
}
// The marking is a 0.96 mm stroke. Filter each axis separately so the
// foreshortened edges and the corners keep continuous subpixel coverage.
fn plateMark(xy:vec2f, pixel:vec2f)->f32{
 let d=abs(xy)-vec2f(161.,156.);
 let px=max(pixel,vec2f(.0001));
 let halfWidth=clamp(.41*px,vec2f(.48),vec2f(1.6));
 let filterRadius=.72*px;
 let outer=smoothstep(-filterRadius,filterRadius,halfWidth-d);
 let inner=smoothstep(-filterRadius,filterRadius,-halfWidth-d);
 return outer.x*outer.y-inner.x*inner.y;
}
fn band(x:f32,width:f32)->f32{
 let t=x/width;
 return exp(-t*t);
}
fn ztop(i:u32)->f32 {return heights[i];}
// Binary search the actual slicing schedule, including the partial top layer.
fn bead(z:f32)->vec2f {
 var a=0u;
 var b=u32(u.finish.y)-1u;
 for(var i=0;i<13;i++){
   if(a>=b){break;}
   let mid=(a+b)/2u;
   if(ztop(mid)<z){a=mid+1u;}else{b=mid;}
 }
 let bottom=select(0.,ztop(max(a,1u)-1u),a>0u);
 let height=max(.001,ztop(a)-bottom);
 return vec2f(2.*clamp((z-bottom)/height,0.,1.)-1.,height);
}
@fragment fn fs(o:Out)->@location(0) vec4f{
 let p=o.pos;
 let k=o.color.w;
 var n=normalize(o.norm);
 let v=normalize(u.eye.xyz-p);
 var layer=o.layer;
 let dz=max(0.00001,fwidth(p.z));
 let gradient=max(0.0001,fwidth(o.layer.x));
 var layerPixels=2./gradient;
 if(k==11.) {
   layer=bead(p.z+u.state.z);
   layerPixels=layer.y/dz;
 }
 let pitch=layer.y*1.95*u.state.w*o.clip.w*length(v.xy);
 let ridges=smoothstep(2.3,5.8,min(pitch,layerPixels));
 let tangentZ=vec3f(0.,0.,1.)-n*n.z;
 n=normalize(n+tangentZ*(.092*sin(3.14159*layer.x)*ridges));
 let rear=dot(n,v)<0.;
 if(rear){n=-n;}
 let l=normalize(vec3f(-.48,-.64,1.));
 let r=reflect(-v,n);
 // Derivatives must be evaluated before material-dependent branches.
 let dx=dpdx(p.xy);
 let dy=dpdy(p.xy);
 let g=grid(p.xy/20.);let major=grid(p.xy/100.);
 let base=o.color.rgb;
 let ndv=clamp(1.-dot(n,v),0.,1.);
 let edge=ndv*ndv*ndv;
 let winding=1.-smoothstep(.22,.6,fwidth(p.x/1.75));
 let grain=fract(52.982*fract(dot(floor(o.clip.xy),vec2f(.06711056,.00583715))))-.5;
 if(k==2.){return vec4f(base,1.);}
 if(k>=6. && k<=8.){
  if(rear){discard;}
  let pane=dot(r,vec3f(.92,-.16,.36));
  let window=band(pane+.4,.18)+.32*band(pane-.34,.037)+.5*band(r.z-.44,.12);
  let gradient=clamp((p.z+370.)*.00092,.0,1.);
  if(k==7. || k==8.){
   // One curved outer surface per piece, cut at the lid's parting line.
   if((k==7. && p.z<377.) || (k==8. && (p.z>=377. || p.z<218.))){discard;}
   let side=smoothstep(.32,.85,abs(n.x));
   let seam=band(p.z-377.,1.6);
   let bead=band(p.z-380.,1.25)+.52*band(p.z-225.,1.15);
   let border=max(1.-smoothstep(228.,232.,p.z),1.-smoothstep(4.,6.,abs(p.z-377.)));
   let strip=band(r.x+.53,.087)*smoothstep(.1,.75,r.z+.2)+.45*band(r.x-.8,.065);
   let skylight=.15*band(r.z-.64,.21)+.12*band(r.z-.25,.044);
   let sweep=band(p.x+.32*p.z+.24*p.y+85.-v.x*165.,17.);
   let gloss=.064+.092*window+.32*edge+.39*strip+skylight+.10*sweep;

   let tint=vec3f(.78,.9,1.)*(gloss+.022*side);
   let rubber=vec3f(.065,.076,.086)+.13*bead+.072*edge-.035*seam;
   let alpha=select(.55+.22*side,.52+.25*side,k==8.);
   return vec4f(mix(tint,rubber,border),mix(min(.96,alpha+.36*edge),1.,border));
  }
  let reflectance=vec3f(.56,.76,1.)*(.067+.105*gradient+.26*window+.4*edge);
  // Subtle reflected soft boxes make the closed and swung-out pane legible.
  let lateral=select(p.x,-p.y-472.,abs(n.x)>.8);
  let line=lateral+.44*(p.z+100.)-135.*dot(v,vec3f(-n.y,n.x,0.));
  let sheen=.24*band(line+145.,26.)+.073*band(line+103.,7.)+.095*band(line-137.,72.);
  return vec4f(reflectance+vec3f(.8,.93,1.)*sheen, .27+.48*edge+.12*window+sheen*.4);
 }
 let vis=shadowLight(p,n,k==4.);
 if(k==4.){
  let scale=select(1.,.24,u.eye.w%16.==4.);
  let q=abs(p.xy)/scale;
  let dist=length(q);
  let baseLight=exp(-dist*.0015);
  let foot=length(max(q-vec2f(193.,231.),vec2f(0.)));
  let soft=select(1.,mix(.58,1.,smoothstep(0.,160.,foot)),u.eye.w%16.==1.);
  let floor=vec3f(.075,.091,.115)+vec3f(.18,.202,.225)*baseLight+(g*.012+major*.023)*exp(-length(p.xy)*.002);
  return vec4f(floor*soft*(1.-.32*(1.-vis)*baseLight),1.);
 }
 let fill=normalize(vec3f(.64,-.49,.32));
 let rim=normalize(vec3f(.48,.76,.58));
 let key=max(0.,dot(n,l));
 let side=max(0.,dot(n,fill));
 let back=max(0.,dot(n,rim));
 let gloss=max(0.,dot(n,normalize(v+l)));
 let cool=vec3f(.72,.86,1.);
 let keyPower=.38+.62*vis;
 let sky=.45+.12*n.z;
 var c=base*(sky+.53*key*keyPower+.185*side+.24*back);
 c+=cool*(.075*edge+.15*pow(gloss,48.)*keyPower+.06*back);
 if(k==1.){
  // Soft box reflections and two long light strips along polished rails.
  let ceiling=band(r.z-.69,.28);
  let strip=band(r.z-.43,.073)+.57*band(r.z+.63,.105);
  let vertical=band(abs(r.x)-.83,.115);
  let bright=smoothstep(.19,.6,base.g);
  let tint=mix(cool,vec3f(1.,.97,.9),.65*bright);
  let roll=.82+.14*smoothstep(-390.,150.,p.z)+.095*band(p.y+166.,127.);
  c=c*roll*(.88+.14*ceiling+.07*vertical);
  c+=tint*(.16*edge+.078*vertical+.19*ceiling+.26*strip)*(.48+.52*bright)*(.72+.28*vis);
  c+=pow(gloss,95.)*.19*keyPower+grain*.009;
 }
 if(k==3.){
  let top=smoothstep(.93,.999,o.norm.z);
  let ink=plateMark(p.xy,sqrt(dx*dx+dy*dy))*top;
  c=base*(.68+.29*vis)+vec3f(.145,.116,.077)*band(r.y-.8,.34);
  c+=grain*.036+top*(.042*g+.062*major);
  c=mix(c,vec3f(.89,.71,.38),ink);
  c*=1.-.21*(1.-vis);
 }
 if(k==5. || k==9. || k<0. || k==10. || k==11.){
  let spec=pow(gloss,23.);
  let satin=pow(max(dot(normalize(v+rim),n),0.),16.);
  c=base*(.50+.09*n.z+.44*key*keyPower+.17*side+.23*back);
  c+=(.17*spec*keyPower+.126*edge+.14*satin)*mix(cool,base,.28)+vec3f(.11,.095,.08)*pow(gloss,89.)*keyPower;
  c*=.89+.11*vis;
  if(k==9.){c*=1.+.046*winding*cos(p.x*3.59039);}
  else{
   let lx=abs(layer.x);let lx2=lx*lx;
   let finish=select(0.,u.finish.x,u.finish.z>0. && k!=10.);
   let diffuse=base*(.455+.115*n.z+.49*key*keyPower+.18*side+.22*back);
   let fresnel=.07*edge*cool;
   if(finish==1.){
     // Matte PLA: broad, dim highlights.
     c=diffuse+fresnel+.069*pow(gloss,11.)*keyPower*cool+grain*.009;
   }else if(finish==2.){
     // Silk PLA: anisotropic reflection tangent to the print plane.
     let fiber=normalize(vec3f(-n.y,n.x,0.)+vec3f(1e-6,0.,0.));
     let streak=pow(max(0.,1.-abs(dot(fiber,normalize(l+v)))),6.)*pow(gloss,5.);
     c=diffuse*.94+fresnel*1.65+mix(cool,base,.52)*(.37*streak+.17*satin+.17*spec)*keyPower;
   }else if(finish==3.){
     // Opaque PETG.
     c=diffuse*.98+cool*(.30*pow(gloss,75.)*keyPower+.22*edge+.09*satin);
   }else if(k==10.) {
     c=diffuse+fresnel+.075*spec*keyPower;
   }else{
     c=diffuse+fresnel+.12*spec*keyPower*cool+.062*satin*mix(cool,base,.4);
   }
   c*=.93+.07*vis;
   c*=1.-.036*lx2*lx2*lx*ridges*(1.-abs(n.z)*.82);
  }
 }
 // Alternating support ribs expose top faces every other layer. Reduce
 // their lighting contrast when the gap is smaller than a screen pixel.
 if(k<0.){
  let supportPitch=-k*1.95*u.state.w*o.clip.w*length(v.xy);
  let resolved=smoothstep(1.,3.2,supportPitch);
  c=mix(base*(.82+.06*vis)+.018,c,.14+.86*resolved);
 }
 // Local work lamp and recessed light bars.
 let glow=exp(-distance(p,u.focus.xyz)/33.);
 let lamp=(band(abs(p.x)-161.,30.)*band(p.y-214.,37.)+band(abs(p.x)-206.,30.)*band(p.y+56.,50.))*band(p.z+100.,222.);
 c+=glow*vec3f(.105,.081,.05)+lamp*cool*.19;
 c=mix(c,vec3f(.865)+.135*(1.-exp(-max(c-.865,vec3f(0.))/.135)),step(vec3f(.865),c));
 return vec4f(c,1.);
}
