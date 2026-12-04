import json,sys
rows=json.load(open(sys.argv[1] if len(sys.argv)>1 else 'grid.json'))
ok=[r for r in rows if r['failRate']<0.1]
def dom(a,b): # a dominates b on profit, stars, -stress, harmony
    ka=(a['profit'],a['stars'],-a['stress'],a['harmony']); kb=(b['profit'],b['stars'],-b['stress'],b['harmony'])
    return all(x>=y for x,y in zip(ka,kb)) and any(x>y+1e-9 for x,y in zip(ka,kb))
# coarse: tolerance so noise does not create fake frontier points
def domt(a,b): return a['profit']>=b['profit']+300 and a['stars']>=b['stars']+0.05 and a['stress']<=b['stress']-2 and a['harmony']>=b['harmony']+2
front=[r for r in ok if not any(domt(o,r) for o in ok)]
print(len(rows),'policies,',len(ok),'viable,',len(front),'on frontier')
def show(r): return f"{r['open']:8} {r['accept']:13} min{r['minStay']} T{r['tier']} R{r['rooms']} €{r['price']:3}  profit {r['profit']:7.0f} stars {r['stars']:.2f} stress {r['stress']:3.0f} harm {r['harmony']:3.0f} nights {r['nights']:3.0f} fail {r['failRate']:.2f}"
print('-- top profit'); [print(show(r)) for r in sorted(ok,key=lambda r:-r['profit'])[:12]]
print('-- best profit with harmony>=70'); [print(show(r)) for r in sorted([r for r in ok if r['harmony']>=70],key=lambda r:-r['profit'])[:8]]
print('-- best profit with harmony>=85'); [print(show(r)) for r in sorted([r for r in ok if r['harmony']>=85],key=lambda r:-r['profit'])[:8]]
print('-- best profit with stars>=4.4'); [print(show(r)) for r in sorted([r for r in ok if r['stars']>=4.4],key=lambda r:-r['profit'])[:8]]
print('-- fails'); print(sum(1 for r in rows if r['failRate']>=0.1))
