import numpy as np, sys
m=1140.5; Iz=1582.8; L=2.475; b=1.5434; a=L-b
def sim(v,Cf,Cr,sig,delta_ss,ramp=0.15,T=4.5,dt=1e-3,Iz=Iz,steer_lag=0.0):
    # states: beta, r, Ff, Fr (lagged tyre forces; Ff>0 acts left)
    beta=r=Ff=Fr=0.0; out=[]; dl=0.0
    for k in range(int(T/dt)):
        t=k*dt
        d_cmd=delta_ss*min(t/ramp,1.0)
        if steer_lag>0: dl+= (d_cmd-dl)*dt/steer_lag
        else: dl=d_cmd
        af=dl-(beta+a*r/v)   # front slip (left positive steer): force left = Cf*(delta - beta - a r/v)
        ar=-(beta-b*r/v)
        Ffs=Cf*af; Frs=Cr*ar
        if sig>0:
            tau=sig/v
            Ff+= (Ffs-Ff)*dt/tau; Fr+=(Frs-Fr)*dt/tau
        else: Ff,Fr=Ffs,Frs
        bd=(Ff+Fr)/(m*v)-r
        rd=(a*Ff-b*Fr)/Iz
        beta+=bd*dt; r+=rd*dt
        out.append((t,r))
    o=np.array(out); return o
def metrics(o):
    t,r=o.T; css=r[(t>3)&(t<4)].mean(); ov=(r.max()-css)/css*100
    t90=t[np.argmax(r>=0.9*css)]-0.075
    return css,ov,t90
if __name__=="__main__":
    Cf,Cr=float(sys.argv[1]),float(sys.argv[2])
    K=m/L*(b/Cf-a/Cr)
    print("K rad/(m/s2)",K, "deg/g",np.degrees(K*9.81))
    for kmh in (60,80,100,120,140):
        v=kmh/3.6
        res=[]
        for sig in (0,0.28,0.5,1.0):
            # steady: r = v/(L+K v^2) delta ; pick delta for a=0.4g: a=v r
            delta=0.4*9.81*(L+K*v*v)/(v*v)
            o=sim(v,Cf,Cr,sig,delta); css,ov,t90=metrics(o)
            res.append(f"sig {sig:4.2f}: ov {ov:5.1f}% t90 {t90:.3f}")
        # characteristic: wn, zeta of the 2nd order without lag
        A=(Cf*Cr*L*L)/(m*Iz*v*v)*(1+(m/(L*L))*(b/Cf-a/Cr)*v*v)*(1)  # careful: Abe: wn^2 = (Cf Cr L^2/(m Iz v^2))(1+K_s v^2), Ks=-(m/(2 L^2))(a Kf - b Kr)->  = m/L^2 (b/Cf - a/Cr)
        wn=np.sqrt(A)
        zeta=(m*(a*a*Cf+b*b*Cr)+Iz*(Cf+Cr))/(2*np.sqrt(m*Iz*Cf*Cr*L*L*(1+K*m/ m*0)))/1
        print(kmh, " | ".join(res))
