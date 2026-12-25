a = [for k in(var.l) : k]
b = [for k in[1] : k]
c = { for k, v in{ a = 1 } : k => v }
d = [for k in"x" : k]
e = [for k in/* c */var.l : k]
f = [for k in!true : k]
g = [for in in in : in if if]
h = [for inx in index : inx if iffy]
i = [for k in var.l : ifk if ifk]
j = [for k in var.l : k if(k)]
k = [for k in var.l : k if!k]
l = [for k in var.l : 1if true]
m = [for k in var.l : (k)if true]
n = { for k in var.l : k => k...if true }
o = "%{if(true)}x%{endif}%{for x in(var.l)}x%{endfor}"
p = [forx, for_(1), (for)]
q = [1, for]
