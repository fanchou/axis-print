// Contact light adapted from the CNC viewport. Reverse-Z, near plane 0.5 mm.
@group(0) @binding(0) var colour:texture_2d<f32>;
@group(0) @binding(1) var depth:texture_depth_multisampled_2d;
@group(0) @binding(2) var visibility:texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) id:u32)->@builtin(position) vec4f {
    let p=vec2f(f32((id<<1u)&2u),f32(id&2u));
    return vec4f(p*2.-1.,0.,1.);
}

struct Camera {
    lo:vec2i, hi:vec2i, near:f32, far:f32, pixel:f32,
}
fn camera()->Camera {
    let size=vec2i(textureDimensions(depth));
    return Camera(vec2i(0),size-1,0.5,30000.,0.513/f32(size.y));
}
fn distanceAt(pixel:vec2i,c:Camera)->f32 {
    return c.near/max(c.near/c.far,textureLoad(depth,clamp(pixel,c.lo,c.hi),0));
}
fn slope(a:f32,b:f32,tolerance:f32)->f32 {
    let one=select(b,a,abs(a)<abs(b));
    return select(one,.5*(a+b),abs(a-b)<tolerance);
}

@fragment fn contact(@builtin(position) coord:vec4f)->@location(0) f32 {
    let p=vec2i(coord.xy)*2;
    let c=camera();
    if any(p>=c.hi)||any(p<=c.lo) {return 1.;}
    let z=distanceAt(p,c);
    if z>=c.far*.99 {return 1.;}
    let scale=z*c.pixel;
    let invScale=1./scale;
    let cell=clamp(.12*invScale,0.,3.);
    let step=i32(clamp(ceil(cell*1.4),2.,5.));
    let span=f32(step)*scale;
    let x=vec2i(step,0);
    let y=vec2i(0,step);
    let tol=span*1.8;
    let dx=slope(z-distanceAt(p-x,c),distanceAt(p+x,c)-z,tol);
    let dy=slope(z-distanceAt(p-y,c),distanceAt(p+y,c)-z,tol);
    let normal=normalize(vec3f(dx,dy,span));
    let radius=clamp(f32(c.hi.y-c.lo.y+1)*.061,11.,76.);
    let invR2=1.36/(radius*radius);
    let cellBias=cell*.78;
    let seed=fract(52.982*fract(dot(vec2f(coord.xy),vec2f(.06711056,.00583715))));
    let ang=seed*1.67;
    var dir=vec2f(cos(ang),sin(ang));
    var occ=0.;
    for(var i=0;i<20;i++){
        let f=(f32(i)+.4)*.05;
        let delta=round(dir*(1.55+radius*f*f));
        let other=clamp(p+vec2i(delta),c.lo,c.hi);
        let v=vec3f(vec2f(other-p),(z-distanceAt(other,c))*invScale);
        let len2=dot(v,v);
        let facing=max((dot(normal,v)-cellBias)*inverseSqrt(max(1.,len2))-.082,0.);
        occ+=facing/(1.+len2*invR2);
        dir=vec2f(-.737369*dir.x-.67549*dir.y,.67549*dir.x-.737369*dir.y);
    }
    return clamp(1.-.149*occ,.39,1.);
}

@fragment fn fs(@builtin(position) coord:vec4f)->@location(0) vec4f {
    let p=vec2i(coord.xy);
    let raw=textureLoad(colour,p,0).rgb;
    let c=camera();
    if any(p>=c.hi)||any(p<=c.lo) {return vec4f(raw,1.);}
    let z=distanceAt(p,c);
    if z>=c.far*.99 {return vec4f(raw,1.);}
    let vhi=vec2i(textureDimensions(visibility))-1;
    var shade=0.;
    var weight=0.;
    let invSigma=1./max(2.4*z*c.pixel,.12);
    for(var j=-1;j<=1;j++){
        let wy=2-abs(j);
        for(var i=-1;i<=1;i++){
            let q=p+vec2i(i,j)*2;
            let qc=clamp(q,c.lo,c.hi);
            let d=(distanceAt(qc,c)-z)*invSigma;
            let w=f32((2-abs(i))*wy)/(1.+d*d);
            shade+=w*textureLoad(visibility,clamp(qc>>vec2u(1u),vec2i(0),vhi),0).r;
            weight+=w;
        }
    }
    let uv=(coord.xy-vec2f(c.lo))/vec2f(c.hi-c.lo+1)-.5;
    let vignette=1.-dot(uv,uv)*.28;
    let preserve=smoothstep(.86,1.,min(min(raw.r,raw.g),raw.b));
    return vec4f(raw*mix(shade/weight*vignette,1.,preserve),1.);
}
