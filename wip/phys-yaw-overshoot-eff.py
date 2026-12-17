import numpy as np, sys
m=1140.5; L=2.475; b=1.5434; a=L-b
for car,lock in (('ours',0.6),('ngp',None)):
  for kmh in (60,80,100,120,140):
    p=f'/tmp/phys-yaw-overshoot-a/tr/{car}_{kmh}.csv'
    amp=float(open(p).readline().split()[2]); d=np.genfromtxt(p,delimiter=',',skip_header=2)
    s=(d[:,0]>3)&(d[:,0]<4); r=np.radians(d[s,2].mean()); g=d[s,3].mean(); beta=-np.radians(d[s,4].mean())
    v=kmh/3.6; ay=g*9.81
    Ff=m*ay*b/L/2; Fr=m*ay*a/L/2  # per wheel
    if lock:
        delta=amp*lock
        af=delta-beta-a*r/v; ar=-(beta-b*r/v)
        print(f"{car} {kmh} g {g:.3f} r {np.degrees(r):.2f} beta_left {np.degrees(beta):.2f} af {np.degrees(af):.2f} ar {np.degrees(ar):.2f}  Cf_axle {2*Ff/af/1e3:.0f} Cr_axle {2*Fr/ar/1e3:.0f} kN/rad")
