import numpy as np, sys
d='/tmp/phys-yaw-overshoot-b/dump/'
groups={'ngp':[1,4,7,10,13],'ours':[19,22,25,28,31]}
for car,ids in groups.items():
  for kmh,i in zip((60,80,100,120,140),ids):
    f=d+f'{i:03d}-pad-stepsteer.csv'
    head=open(f).readline().strip().split(',')
    a=np.genfromtxt(f,delimiter=',',skip_header=1)
    col=lambda n:a[:,head.index(n)] if n in head else None
    since=a[:,1]; m=(since>3)&(since<4)
    nh=len(head)
    # axle columns are the last 8
    ax=a[:,-8:]
    # steer angle of front wheels: axle direction in car frame; straight = (0,±1)
    steer=[np.degrees(np.arctan2(ax[m,2*k].mean(), abs(ax[m,2*k+1].mean()))) for k in range(4)]
    load=[col(f'load{k}')[m].mean() for k in range(4)]
    sy=[col(f'sy{k}')[m].mean() for k in range(4)]
    fy=[col(f'fy{k}')[m].mean() for k in range(4)]
    print(f"{car} {kmh}: steer angle FL {steer[0]:.2f} FR {steer[1]:.2f} rear {steer[2]:.2f}/{steer[3]:.2f} deg; loads {[round(x) for x in load]}; lat slip {[round(x,4) for x in sy]}; Fy {[round(x) for x in fy]}")
    afront=(fy[0]+fy[1]); 
    print("      axle Cf_eff %.0f Cr_eff %.0f  (Fy/slip)"%(abs(fy[0]+fy[1])/abs((sy[0]*0.5+sy[1]*0.5)) if sy[0] else 0, abs(fy[2]+fy[3])/abs((sy[2]*0.5+sy[3]*0.5)) if sy[2] else 0))
print('--- kinematic slips')
a_,b_=0.9316,1.5434
for car,ids in groups.items():
  for kmh,i in zip((60,80,100,120,140),ids):
    f=d+f'{i:03d}-pad-stepsteer.csv'
    head=open(f).readline().strip().split(',')
    a=np.genfromtxt(f,delimiter=',',skip_header=1)
    m=(a[:,1]>3)&(a[:,1]<4)
    v=a[m,head.index('v')].mean(); beta=np.radians(a[m,head.index('beta')].mean()); wz=a[m,head.index('wz')].mean()
    ax=a[:,-8:]
    steer=np.mean([np.arctan2(ax[m,1].mean(), abs(ax[m,0].mean())), np.arctan2(-ax[m,3].mean(), abs(ax[m,2].mean()))])
    print(car,kmh,f"v {v:.2f} beta_ccw {np.degrees(beta):.2f} wz {np.degrees(wz):.2f}  ar {np.degrees(wz*a_/v):.2f} steer {np.degrees(steer):.2f}", "alpha_f_kin %.2f alpha_r_kin %.2f"%(np.degrees(steer-beta-wz*a_/v) , np.degrees(-(beta-wz*b_/v))))
