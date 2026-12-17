import sys, numpy as np
from scipy.optimize import least_squares
def load(p):
    amp=float(open(p).readline().split()[2])
    d=np.genfromtxt(p,delimiter=',',skip_header=2); return amp,d
def metrics(amp,d):
    t,s,r,g,b=d.T
    css=r[(t>3)&(t<4)].mean(); sign=1 if css>=0 else -1
    ov=((r*sign).max()-abs(css))/abs(css)*100
    i=np.argmax(r*sign>=0.9*abs(css)); t90=t[i]-0.075
    return css,ov,t90
def fit(amp,d):
    # steer: ramp 0.15 s then const; r(t) = K * (G2 * steer)(t), G2 = wn^2/(s^2+2 z wn s+wn^2) with a zero (1+Ts)
    t,s,r,g,b=d.T
    css=r[(t>3)&(t<4)].mean()
    m=(t<3)
    def model(p):
        K,wn,z,T=p
        # simulate via discrete state space on t grid (fine) 
        dt=0.001; tt=np.arange(0,3,dt); st=np.interp(tt,t,s)
        x=0;v=0;out=[];dst=np.gradient(st,dt)
        for k in range(len(tt)):
            # y'' + 2 z wn y' + wn^2 y = wn^2 K (s + T s')
            u=wn*wn*K*(st[k]+T*dst[k])
            a=u-2*z*wn*v-wn*wn*x
            v+=a*dt; x+=v*dt; out.append(x)
        return np.interp(t[m],tt,out)
    def res(p): return model(p)-r[m]
    p0=[css/s[-1],10,0.6,0.1]
    f=least_squares(res,p0,bounds=([0,2,0.05,-0.5],[1e4,50,3,1]))
    return f.x, np.sqrt(np.mean(f.fun**2))
for car in sys.argv[2:]:
  for kmh in (60,80,100,120,140):
    try: amp,d=load(f'{sys.argv[1]}/{car}_{kmh}.csv')
    except Exception as e: print(car,kmh,'missing'); continue
    css,ov,t90=metrics(amp,d); (K,wn,z,T),rms=fit(amp,d)
    g=d[(d[:,0]>3)&(d[:,0]<4),3].mean()
    print(f"{car:5s} {kmh:4d} amp {amp:.4f} g {g:.3f} rss {css:6.2f} gain {css/amp:7.1f} ov {ov:5.1f}% t90 {t90:.3f}  fit wn {wn:5.2f} rad/s ({wn/6.283:.2f} Hz) zeta {z:.2f} T {T:.3f} rms {rms:.2f}")
