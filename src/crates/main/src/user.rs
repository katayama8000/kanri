use kanri_domain::{Error, user::UserRepository};

pub fn create_user(repository: &dyn UserRepository, display_name: &str) -> Result<(), Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let user = kanri_command::user::create_user(repository, id, display_name)?;
    println!("Created user {} ({})", user.id, user.display_name);
    Ok(())
}
