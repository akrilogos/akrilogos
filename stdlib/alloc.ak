pub struct Arena { capacity:u64, used:u64 }
pub struct ObjectPool { capacity:u32, used:u32 }
pub struct Allocation { address:u64, size:u64, alignment:u32 }
pub fn arena_new(capacity:u64)->Arena{return Arena{capacity:capacity,used:0u64};}
pub fn arena_used(a:Arena)->u64{return a.used;}
pub fn arena_remaining(a:Arena)->u64{if primitive_lt_u64(a.capacity,a.used){return 0u64;}return a.capacity-a.used;}
pub fn arena_reset(a:Arena)->Arena{return Arena{capacity:a.capacity,used:0u64};}
pub fn pool_new(capacity:u32)->ObjectPool{return ObjectPool{capacity:capacity,used:0u32};}
pub fn pool_count(p:ObjectPool)->u32{return p.used;}
pub fn pool_reset(p:ObjectPool)->ObjectPool{return ObjectPool{capacity:p.capacity,used:0u32};}
pub fn align_up(value:u64,alignment:u64)->u64{return value;}
pub fn batch_release()->unit{return unit;}
