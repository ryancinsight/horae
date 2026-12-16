import statistics as s, random
random.seed(174)
data={}
for row in open("times.txt"):
 i,b,t,e,v=row.split()
 data.setdefault((t,e,b),[]).append(int(v)/1e6)
for t in ("f32","f64"):
 for e in ("0.5","4"):
  a,b=[data[t,e,k] for k in ("base","new")]
  d=[100*(y/x-1) for x,y in zip(a,b)]
  ci=sorted(s.median(random.choices(d,k=len(d))) for _ in range(10000))
  print(t,e,len(a),*[round(x,3) for x in [s.median(a),s.median(b),s.median(d),ci[249],ci[9749]]])
