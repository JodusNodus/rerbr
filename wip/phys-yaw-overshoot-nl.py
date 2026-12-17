import numpy as np, sys
from scipy.interpolate import RegularGridInterpolator
T=np.genfromtxt('/tmp/phys-yaw-overshoot-tyre.csv',delimiter=',',skip_header=1)
loads=np.unique(T[:,0]); degs=np.unique(T[:,1])
F=T[:,2].reshape(len(loads),len(degs))
interp=RegularGridInterpolator((loads,degs),F,bounds_error=False,fill_value=None)
def fy(load,alpha):  # alpha rad, sign-odd
    return np.sign(alpha)*interp((np.clip(load,loads[0],loads[-1]),min(abs(np.degrees(alpha)),degs[-1])))
m=1140.5; Iz=1582.8; L=2.475; b=1.5434; a=L-b; h=0.531; t=1.446
wf=m*9.81*b/L/2; wr=m*9.81*a/L/2   # per wheel
def sim(v,amp,sig,share=0.61,k=0.566,ramp=0.15,T=4.5,dt=5e-4,Iz=Iz):
    beta=r=0.0; Ff=Fr=0.0; out=[]
    for n in range(int(T/dt)):
        tt=n*dt; d=amp*k*min(tt/ramp,1.0)
        ay=(Ff+Fr)/m
        dT=m*ay*h/t
        af=d-(beta+a*r/v); ar=-(beta-b*r/v)
        Ffs=fy(wf+share*dT,af)+fy(wf-share*dT,af)
        Frs=fy(wr+(1-share)*dT,ar)+fy(wr-(1-share)*dT,ar)
        if sig>0:
            tau=sig/v; Ff+=(Ffs-Ff)*dt/tau; Fr+=(Frs-Fr)*dt/tau
        else: Ff,Fr=Ffs,Frs
        beta+=((Ff+Fr)/(m*v)-r)*dt
        r+=(a*Ff-b*Fr)/Iz*dt
        out.append((tt,np.degrees(r),ay/9.81,np.degrees(beta)))
    return np.array(out)
def met(o):
    t,r,g,bt=o.T; s=(t>3)&(t<4); css=r[s].mean()
    ov=(r.max()-css)/css*100; t90=t[np.argmax(r>=0.9*css)]-0.075
    return css,g[s].mean(),ov,t90
if __name__=="__main__":
    cases=[(80,0.1702),(100,0.1291),(120,0.1111),(140,0.1003),(80,0.0523),(100,0.0411),(120,0.0349),(140,0.0298)]
    for sig in (0,0.28):
        print("sigma",sig)
        for kmh,amp in cases:
            css,g,ov,t90=met(sim(kmh/3.6,amp,sig)); print(f"  {kmh} amp {amp}: r_ss {css:.2f} g {g:.3f} ov {ov:.1f} % t90 {t90:.3f}")
