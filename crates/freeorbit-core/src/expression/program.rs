//! Arena nodes and an iterative evaluator: no recursive value-stack or drop.
use super::Semantics;
pub(super) enum Key<'a> {
    Identifier(&'a str),
    Quoted(&'a str),
}
pub(super) enum Node<'a> {
    Literal(&'a str),
    Variable(&'a str),
    Unary(&'static str, usize),
    Binary(&'static str, usize, usize),
    Select(usize, usize, usize),
    Call(&'a str, Vec<usize>),
    Array(Vec<usize>),
    Record(Vec<(Key<'a>, usize)>),
    Index(usize, usize),
    Member(usize, &'a str),
}
pub(super) struct Program<'a> {
    pub nodes: Vec<Node<'a>>,
    pub root: usize,
}
enum Task<'a> {
    Eval(usize),
    Unary(&'static str),
    Binary(&'static str),
    Index,
    Member(&'a str),
    Call(&'a str, usize),
    Array(usize),
    Record(Vec<String>),
    Logical(&'static str, usize),
    LogicalRight,
    Select(usize, usize),
    SelectBoth(bool),
}
impl Program<'_> {
    pub fn evaluate<S: Semantics>(&self, semantics: &mut S) -> Result<S::Value, String> {
        let mut tasks = vec![Task::Eval(self.root)];
        let mut values = Vec::new();
        while let Some(task) = tasks.pop() {
            match task {
                Task::Eval(index) => match &self.nodes[index] {
                    Node::Literal(text) => values.push(semantics.literal(text)?),
                    Node::Variable(name) => values.push(semantics.variable(name)?),
                    Node::Unary(op, node) => {
                        tasks.push(Task::Unary(op));
                        tasks.push(Task::Eval(*node));
                    }
                    Node::Binary(op, left, right) => {
                        if matches!(*op, "&&" | "||") {
                            tasks.push(Task::Logical(op, *right));
                            tasks.push(Task::Eval(*left));
                        } else {
                            tasks.push(Task::Binary(op));
                            tasks.push(Task::Eval(*right));
                            tasks.push(Task::Eval(*left));
                        }
                    }
                    Node::Select(cond, yes, no) => {
                        tasks.push(Task::Select(*yes, *no));
                        tasks.push(Task::Eval(*cond));
                    }
                    Node::Call(name, args) => {
                        tasks.push(Task::Call(name, args.len()));
                        tasks.extend(args.iter().rev().map(|i| Task::Eval(*i)));
                    }
                    Node::Array(items) => {
                        tasks.push(Task::Array(items.len()));
                        tasks.extend(items.iter().rev().map(|i| Task::Eval(*i)));
                    }
                    Node::Record(fields) => {
                        let keys = fields
                            .iter()
                            .map(|(key, _)| match key {
                                Key::Identifier(k) => Ok((*k).to_owned()),
                                Key::Quoted(k) => semantics.key(k),
                            })
                            .collect::<Result<Vec<_>, String>>()?;
                        tasks.push(Task::Record(keys));
                        tasks.extend(fields.iter().rev().map(|(_, i)| Task::Eval(*i)));
                    }
                    Node::Index(value, index) => {
                        tasks.push(Task::Index);
                        tasks.push(Task::Eval(*index));
                        tasks.push(Task::Eval(*value));
                    }
                    Node::Member(value, name) => {
                        tasks.push(Task::Member(name));
                        tasks.push(Task::Eval(*value));
                    }
                },
                Task::Unary(op) => {
                    let v = pop(&mut values)?;
                    values.push(semantics.unary(op, v)?);
                }
                Task::Binary(op) => {
                    let right = pop(&mut values)?;
                    let left = pop(&mut values)?;
                    values.push(semantics.binary(op, left, right)?);
                }
                Task::Index => {
                    let key = pop(&mut values)?;
                    let value = pop(&mut values)?;
                    values.push(semantics.index(value, key)?);
                }
                Task::Member(name) => {
                    let value = pop(&mut values)?;
                    values.push(semantics.member(value, name)?);
                }
                Task::Call(name, n) => {
                    let args = take(&mut values, n)?;
                    values.push(semantics.call(name, args)?);
                }
                Task::Array(n) => {
                    let items = take(&mut values, n)?;
                    values.push(semantics.array(items)?);
                }
                Task::Record(keys) => {
                    let items = take(&mut values, keys.len())?;
                    values.push(semantics.record(keys.into_iter().zip(items).collect())?);
                }
                Task::Logical(op, right) => {
                    let left = pop(&mut values)?;
                    let truth = semantics.truthy(&left)?;
                    let skip = if op == "&&" { !truth } else { truth };
                    if skip && !semantics.validate_all_branches() {
                        values.push(semantics.boolean(truth)?);
                    } else {
                        tasks.push(Task::LogicalRight);
                        tasks.push(Task::Eval(right));
                    }
                }
                Task::LogicalRight => {
                    let value = pop(&mut values)?;
                    let truth = semantics.truthy(&value)?;
                    values.push(semantics.boolean(truth)?);
                }
                Task::Select(yes, no) => {
                    let cond = pop(&mut values)?;
                    let truth = semantics.truthy(&cond)?;
                    if semantics.validate_all_branches() {
                        tasks.push(Task::SelectBoth(truth));
                        tasks.push(Task::Eval(no));
                        tasks.push(Task::Eval(yes));
                    } else {
                        tasks.push(Task::Eval(if truth { yes } else { no }));
                    }
                }
                Task::SelectBoth(truth) => {
                    let no = pop(&mut values)?;
                    let yes = pop(&mut values)?;
                    values.push(if truth { yes } else { no });
                }
            }
        }
        let value = pop(&mut values)?;
        if !values.is_empty() {
            return Err("invalid expression value stack".into());
        }
        Ok(value)
    }
}
fn pop<V>(values: &mut Vec<V>) -> Result<V, String> {
    values
        .pop()
        .ok_or_else(|| "invalid expression value stack".into())
}
fn take<V>(values: &mut Vec<V>, n: usize) -> Result<Vec<V>, String> {
    let start = values
        .len()
        .checked_sub(n)
        .ok_or("invalid expression value stack")?;
    Ok(values.drain(start..).collect())
}
