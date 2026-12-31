#![no_std]
#![no_main]
mod abi;
struct Parser<'a>(&'a [u8]);
impl Parser<'_>{
 fn peek(&mut self)->u8{
    while self.0.first()==Some(&32){self.0=&self.0[1..]}
    self.0.first().copied().unwrap_or(0)
 }
 fn take(&mut self,ch:u8)->bool{
    if self.peek()==ch{self.0=&self.0[1..];true}else{false}
 }
 fn expr(&mut self,depth:u8,min:u8)->Option<i64>{
    if depth>20{return None}
    let neg=self.take(b'-');
    let mut x=if self.take(b'('){
        let v=self.expr(depth+1,0)?;
        if !self.take(b')'){return None}
        v
    }else{
        if !self.peek().is_ascii_digit(){return None}
        let mut n=0i64;
        while let Some(&b @ b'0'..=b'9')=self.0.first(){
            n=n.checked_mul(10)?.checked_add((b-48)as i64)?;
            self.0=&self.0[1..]
        }n
    };
    if neg{x=x.checked_neg()?}
    loop{
        let op=self.peek();
        let priority=match op{b'+'|b'-'=>1,b'*'|b'/'|b'%'=>2,_=>break};
        if priority<min{break}
        self.0=&self.0[1..];
        let y=self.expr(depth+1,priority+1)?;
        x=match op{b'+'=>x.checked_add(y),b'-'=>x.checked_sub(y),b'*'=>x.checked_mul(y),b'/'=>x.checked_div(y),_=>x.checked_rem(y)}?;
    }
    Some(x)
 }
}
#[no_mangle]
pub extern "C" fn app_entry()->!{
    let mut p=Parser(abi::input());
    if let Some(n)=p.expr(0,0){p.peek();if p.0.is_empty(){abi::number(n)}}
    abi::reply("Invalid expression, overflow or division by zero")
}
