//! Native slice headers are {ptr, i32}. Lengths and offsets count elements.
use super::*;

impl<'a> FunctionIr<'a, '_> {
    pub(super) fn make_view(&mut self, data: Value, length: Value) -> Value {
        let view = self.instruction(
            SLICE,
            format_args!("insertvalue {SLICE} poison, ptr {}, 0", data.operand),
        );
        self.instruction(
            SLICE,
            format_args!(
                "insertvalue {SLICE} {}, i32 {}, 1",
                view.operand, length.operand
            ),
        )
    }

    pub(super) fn array_view(&mut self, address: String, length: u32) -> Value {
        // An array and its first element have the same address.
        self.make_view(
            Value::new("ptr", address),
            Value::constant("i32", u64::from(length)),
        )
    }

    pub(super) fn view_parts(&mut self, view: &Value) -> (Value, Value) {
        let data = self.instruction(
            "ptr",
            format_args!("extractvalue {SLICE} {}, 0", view.operand),
        );
        let length = self.instruction(
            "i32",
            format_args!("extractvalue {SLICE} {}, 1", view.operand),
        );
        (data, length)
    }

    pub(super) fn element_address(
        &mut self,
        element: ValueType,
        data: &str,
        index: &Value,
    ) -> String {
        // GEP sign-extends indices. Widen the unsigned count before using it.
        let offset = self.cast(
            index.clone(),
            scalar_type("usize", self.module.functions.usize_bits),
            "zext",
        );
        self.instruction(
            "ptr",
            format_args!(
                "getelementptr inbounds {element}, ptr {data}, {} {}",
                offset.ty, offset.operand
            ),
        )
        .operand
    }

    pub(super) fn slice_call(&mut self, operation: SliceOp, args: &'a [Expr]) -> Value {
        let (view, element) = if matches!(operation, SliceOp::FromShared | SliceOp::FromMutable) {
            let ExprKind::Copy(place) = &args[0].kind else {
                unreachable!("checked array or slice place")
            };
            let (view, element) = if let Type::Slice { element, .. } =
                &self.inferred_types.place_types[&place.token_offset]
            {
                (self.expr(&args[0]), element.clone())
            } else {
                let (_, address, ty) = self.place_address(place);
                let Type::Array { length, element } = ty else {
                    unreachable!("checked fixed array")
                };
                (self.array_view(address, length), element)
            };
            if args.len() == 1 {
                return view;
            }
            (view, self.local_type(&element))
        } else {
            let view = self.expr(&args[0]);
            if matches!(operation, SliceOp::Len) {
                return self.instruction(
                    "i32",
                    format_args!("extractvalue {SLICE} {}, 1", view.operand),
                );
            }
            let ty = &self.inferred_types.expression_types[&args[0].id];
            (view, self.local_type(ty.slice_element().unwrap()))
        };
        let saved_view = self.spill_before_suspend(&view, &args[1..]);
        let second = self.expr(&args[1]);
        let saved_second = self.spill_before_suspend(&second, &args[2..]);
        let end = args.get(2).map(|arg| self.expr(arg));
        let second = self.reload_spill(second, saved_second);
        let view = self.reload_spill(view, saved_view);
        let (data, len) = self.view_parts(&view);
        match operation {
            SliceOp::FromShared | SliceOp::FromMutable | SliceOp::Subslice => {
                let start = second;
                let end = end.unwrap();
                let ordered = self.instruction(
                    "i1",
                    format_args!("icmp ule i32 {}, {}", start.operand, end.operand),
                );
                let bounded = self.instruction(
                    "i1",
                    format_args!("icmp ule i32 {}, {}", end.operand, len.operand),
                );
                let valid = self.instruction(
                    "i1",
                    format_args!("and i1 {}, {}", ordered.operand, bounded.operand),
                );
                self.trap_unless(&valid);
                let length = self.instruction(
                    "i32",
                    format_args!("sub i32 {}, {}", end.operand, start.operand),
                );
                // A zero offset is valid even on a null empty view. A nonzero
                // offset is at most one past the end of a nonempty allocation.
                let address = self.element_address(element, &data.operand, &start);
                self.make_view(Value::new("ptr", address), length)
            }
            SliceOp::Fill => {
                self.fill_slice(element, &data, &len, &second);
                Value::constant("i8", 0)
            }
            SliceOp::Copy => {
                let (source, count) = self.view_parts(&second);
                let fits = self.instruction(
                    "i1",
                    format_args!("icmp ule i32 {}, {}", count.operand, len.operand),
                );
                let copy = self.fresh_label();
                let done = self.fresh_label();
                self.branch(&fits, copy, done);
                self.label(copy);
                // Disjointness was proved while checking the two arguments.
                // Let LLVM compute the stride including any structure padding.
                let count = self.cast(count, "i64", "zext");
                let end = self.instruction(
                    "ptr",
                    format_args!("getelementptr {element}, ptr null, i64 {}", count.operand),
                );
                let bytes = self.cast(end, "i64", "ptrtoint");
                self.module.runtime.insert(Runtime::SliceCopy);
                writeln!(
                    self.body,
                    "  call void @llvm.memcpy.p0.p0.i64(ptr {}, ptr {}, i64 {}, i1 false)",
                    data.operand, source.operand, bytes.operand
                )
                .unwrap();
                self.jump(done);
                self.label(done);
                fits
            }
            _ => unreachable!("slice constructor, length or split"),
        }
    }

    pub(super) fn for_slice(
        &mut self,
        mode: SliceIteration,
        name: &'a str,
        slice: &'a Expr,
        body: &'a Block,
    ) {
        let view = self.expr(slice);
        let element = self.inferred_types.expression_types[&slice.id]
            .slice_element()
            .unwrap()
            .clone();
        let ty = self.local_type(&element);
        let item_type = mode
            .item_type(&element, slice.id)
            .expect("checked iteration item");
        let emit_body = |this: &mut Self, address: &str, advance, exit| {
            let item = match (&mode, &element) {
                (SliceIteration::Value, _) => {
                    let kind = this.value_kind(this.function.span.file, &this.types, &element);
                    this.load(&ty, address).with_kind(kind)
                }
                (_, Type::Array { length, .. }) => this.array_view(address.to_owned(), *length),
                _ => Value::new("ptr", address.to_owned()).with_kind(ValueKind::Reference),
            };
            this.loops.push(LoopTargets {
                header: advance,
                exit,
                has_break: false,
                has_continue: false,
                cleanup_depth: this.cleanups.len(),
            });
            this.scopes.push(BTreeMap::new());
            this.bind_local(name, item, false, item_type);
            if this.block(body) {
                this.jump(advance);
            }
            this.scopes.pop();
            this.loops.pop();
        };
        if self.task.is_none() {
            let (data, len) = self.view_parts(&view);
            self.slice_loop(ty.clone(), &data, &len, emit_body);
            return;
        }

        // A task can resume in the body without passing through the header.
        // Save both the view and the next cursor before entering user code.
        let saved_view = self.frame_slot(SLICE.into());
        self.store(&saved_view, &view);
        let cursor = self.frame_slot("i32".into());
        self.store(&cursor, &Value::constant("i32", 0));
        let header = self.fresh_label();
        let inside = self.fresh_label();
        let exit = self.fresh_label();
        self.jump(header);
        self.label(header);
        let view = self.load(SLICE, &saved_view);
        let (data, len) = self.view_parts(&view);
        let index = self.load("i32", &cursor);
        let valid = self.instruction(
            "i1",
            format_args!("icmp ult i32 {}, {}", index.operand, len.operand),
        );
        self.branch(&valid, inside, exit);
        self.label(inside);
        let address = self.element_address(ty.clone(), &data.operand, &index);
        let next = self.instruction("i32", format_args!("add nuw i32 {}, 1", index.operand));
        self.store(&cursor, &next);
        emit_body(self, &address, header, exit);
        self.label(exit);
    }

    fn fill_slice(&mut self, element: ValueType, data: &Value, len: &Value, value: &Value) {
        if element == "i8".into() {
            self.module.runtime.insert(Runtime::Fill);
            writeln!(
                self.body,
                "  call void @llvm.memset.p0.i32(ptr {}, i8 {}, i32 {}, i1 false)",
                data.operand, value.operand, len.operand
            )
            .unwrap();
            return;
        }
        self.slice_loop(element, data, len, |this, address, advance, _| {
            this.store(address, value);
            this.jump(advance);
        });
    }

    // A single loop comparison proves each element address in range. An
    // explicit latch keeps the cursor in SSA even with multiple continues.
    fn slice_loop(
        &mut self,
        element: ValueType,
        data: &Value,
        len: &Value,
        emit_body: impl FnOnce(&mut Self, &str, usize, usize),
    ) {
        let entry = self.fresh_label();
        let header = self.fresh_label();
        let body = self.fresh_label();
        let advance = self.fresh_label();
        let done = self.fresh_label();
        let next = self.fresh_value();
        self.jump(entry);
        self.label(entry);
        self.jump(header);
        self.label(header);
        let index = self.instruction(
            "i32",
            format_args!("phi i32 [ 0, %bb{entry} ], [ {next}, %bb{advance} ]"),
        );
        let inside = self.instruction(
            "i1",
            format_args!("icmp ult i32 {}, {}", index.operand, len.operand),
        );
        self.branch(&inside, body, done);
        self.label(body);
        let address = self.element_address(element, &data.operand, &index);
        emit_body(self, &address, advance, done);
        self.label(advance);
        writeln!(self.body, "  {next} = add nuw i32 {}, 1", index.operand).unwrap();
        self.jump(header);
        self.label(done);
    }
}
