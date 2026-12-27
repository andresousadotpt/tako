const LARGEST: f32 = 127.0;

pub fn in_whole_numbers(vector: &[f32]) -> Vec<i8> {
    let highest = vector
        .iter()
        .fold(0.0_f32, |highest, value| highest.max(value.abs()));
    if highest == 0.0 {
        return vec![0; vector.len()];
    }
    vector
        .iter()
        .map(|value| (value / highest * LARGEST).round() as i8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_value_uses_the_whole_range() {
        assert_eq!(in_whole_numbers(&[0.5, -1.0, 0.25]), [64, -127, 32]);
        assert_eq!(in_whole_numbers(&[0.0, 0.0]), [0, 0]);
    }
}
