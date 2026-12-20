pub enum Option { None, Some(u64) }
pub enum Result { Ok(u64), Err(u64) }
pub enum Error { InvalidArgument, OutOfBounds, AllocationFailed, DivisionByZero, IoError, NotFound, Overflow }
pub fn option_is_some(value:Option)->bool{match value{.None{return false;}.Some(_){return true;}}}
pub fn option_unwrap_or(value:Option, fallback:u64)->u64{match value{.None{return fallback;}.Some(v){return v;}}}
pub fn result_is_ok(value:Result)->bool{match value{.Ok(_){return true;}.Err(_){return false;}}}
pub fn result_unwrap_or(value:Result, fallback:u64)->u64{match value{.Ok(v){return v;}.Err(_){return fallback;}}}
