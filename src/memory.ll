; Freestanding memory operations for LLVM-generated libcalls.
define hidden ptr @memset(ptr %dst, i32 %c, i64 %len) "no-builtins" {
  %byte = trunc i32 %c to i8
  %empty = icmp eq i64 %len, 0
  br i1 %empty, label %done, label %fill
fill:
  %i = phi i64 [ 0, %0 ], [ %next, %fill ]
  %p = getelementptr i8, ptr %dst, i64 %i
  store i8 %byte, ptr %p
  %next = add nuw i64 %i, 1
  %end = icmp eq i64 %next, %len
  br i1 %end, label %done, label %fill
done:
  ret ptr %dst
}

define hidden ptr @memcpy(ptr %dst, ptr %src, i64 %len) "no-builtins" {
  call void @__akrt.copy_forward(ptr %dst, ptr %src, i64 %len)
  ret ptr %dst
}

; The forward arm of memmove may overlap. Keep it separate from the
; non-overlap contract of LLVM's recognized memcpy symbol.
define internal void @__akrt.copy_forward(ptr %dst, ptr %src, i64 %len) "no-builtins" {
  %empty = icmp eq i64 %len, 0
  br i1 %empty, label %done, label %copy
copy:
  %i = phi i64 [ 0, %0 ], [ %next, %copy ]
  %s = getelementptr i8, ptr %src, i64 %i
  %d = getelementptr i8, ptr %dst, i64 %i
  %byte = load i8, ptr %s
  store i8 %byte, ptr %d
  %next = add nuw i64 %i, 1
  %end = icmp eq i64 %next, %len
  br i1 %end, label %done, label %copy
done:
  ret void
}

define hidden ptr @memmove(ptr %dst, ptr %src, i64 %len) "no-builtins" {
  %empty = icmp eq i64 %len, 0
  br i1 %empty, label %done, label %direction
direction:
  %forward = icmp ule ptr %dst, %src
  br i1 %forward, label %copy, label %reverse
copy:
  call void @__akrt.copy_forward(ptr %dst, ptr %src, i64 %len)
  ret ptr %dst
reverse:
  %i = phi i64 [ %len, %direction ], [ %prev, %reverse ]
  %prev = sub nuw i64 %i, 1
  %s = getelementptr i8, ptr %src, i64 %prev
  %d = getelementptr i8, ptr %dst, i64 %prev
  %byte = load i8, ptr %s
  store i8 %byte, ptr %d
  %end = icmp eq i64 %prev, 0
  br i1 %end, label %done, label %reverse
done:
  ret ptr %dst
}
