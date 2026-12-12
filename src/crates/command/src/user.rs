use kanri_domain::{
    Error,
    user::{User, UserRepository},
};

pub fn create_user(
    repository: &dyn UserRepository,
    id: String,
    display_name: &str,
) -> Result<User, Error> {
    let user = User::create(id, display_name)?;
    repository.insert_user(&user)?;
    Ok(user)
}
