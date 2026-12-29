use uuid::Uuid;

use crate::fields::traits::into_value::IntoValue;
use crate::fields::traits::simple::SimpleFieldEq;
use crate::fields::traits::simple::SimpleFieldIn;
use crate::impl_FieldType;
use crate::value::Value;

impl_FieldType!(Uuid, Uuid);
impl<'a> IntoValue<'a> for Uuid {
    fn into_value(self) -> Value<'a> {
        Value::Uuid(self)
    }
}
impl SimpleFieldEq<Uuid> for Uuid {}
impl SimpleFieldIn<Uuid> for Uuid {}
